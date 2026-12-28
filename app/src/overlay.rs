//! 屏幕引导标注（移植自 AirCue 的 AnnotationOverlay）：置顶、鼠标穿透的分层窗口。
//! 标注只给用户看：`WDA_EXCLUDEFROMCAPTURE`（Windows 10 2004+）让它不进入下一帧截图。
use crate::win::{self, R, wide};
use serde_json::Value;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

static CURRENT: AtomicIsize = AtomicIsize::new(0);

#[derive(Debug)]
struct Shape {
    kind: String,
    x: i32,
    y: i32,
    x2: i32,
    y2: i32,
    text: String,
}

fn parse(shapes: &Value, w: i32, h: i32) -> R<Vec<Shape>> {
    let list = shapes.as_array().ok_or("shapes must be an array")?;
    let pixel = win::space() == nimbus_core::space::Space::Pixel;
    let px = |v: &Value, len: i32| v.as_f64().map(|n| if pixel { n.clamp(0.0, len as f64) as i32 } else { (n.clamp(0.0, 1000.0) / 1000.0 * len as f64) as i32 });
    list.iter()
        .take(24)
        .map(|s| {
            let (Some(x), Some(y)) = (px(&s["x"], w), px(&s["y"], h)) else { return Err("every shape needs x and y".to_string()) };
            Ok(Shape {
                kind: s["type"].as_str().unwrap_or("rect").to_string(),
                x,
                y,
                x2: px(&s["x2"], w).unwrap_or(x + w / 12),
                y2: px(&s["y2"], h).unwrap_or(y + h / 16),
                text: nimbus_core::text::cut(s["text"].as_str().unwrap_or(""), 80),
            })
        })
        .collect()
}

pub fn clear() {
    let h = CURRENT.swap(0, Ordering::SeqCst);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// 显示标注 `seconds` 秒（2–120）；空列表 = 清除。
pub fn show(shapes: &Value, seconds: u64) -> R<String> {
    let screen = win::screen();
    let shapes = parse(shapes, screen.w, screen.h)?;
    clear();
    if shapes.is_empty() {
        return Ok("Annotations cleared".into());
    }
    let n = shapes.len();
    let seconds = seconds.clamp(2, 120);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let result = window(&shapes, screen.x, screen.y, screen.w, screen.h);
        let hwnd = result.as_ref().map(|h| h.0 as isize).unwrap_or(0);
        let _ = tx.send(result.map(|_| ()));
        if hwnd == 0 {
            return;
        }
        CURRENT.store(hwnd, Ordering::SeqCst);
        let until = Instant::now() + Duration::from_secs(seconds);
        let h = HWND(hwnd as *mut _);
        let mut msg = MSG::default();
        while Instant::now() < until && IsWindow(Some(h)).as_bool() {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        if IsWindow(Some(h)).as_bool() {
            let _ = DestroyWindow(h);
        }
        let _ = CURRENT.compare_exchange(hwnd, 0, Ordering::SeqCst, Ordering::SeqCst);
    });
    rx.recv_timeout(Duration::from_secs(3)).map_err(|_| "overlay did not start".to_string())??;
    Ok(format!("Marked {n} shape(s) on screen for {seconds} s"))
}

/// 在 32 位 DIB 上用 GDI 画图，再把非黑像素设为不透明。
unsafe fn window(shapes: &[Shape], sx: i32, sy: i32, w: i32, h: i32) -> R<HWND> {
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("NimbusOverlay"),
            WS_POPUP,
            sx,
            sy,
            w,
            h,
            None,
            None,
            None,
            None,
        )
        .map_err(|e| e.to_string())?;
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let screen_dc = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen_dc));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(Some(screen_dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|e| e.to_string());
        let drawn = bitmap.map(|bitmap| {
            let old = SelectObject(dc, bitmap.into());
            let thickness = (w / 400).max(3);
            let pen = CreatePen(PS_SOLID, thickness, COLORREF(0x002040FF));
            let old_pen = SelectObject(dc, pen.into());
            let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
            let font = CreateFontW((h / 45).max(16), 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("Microsoft YaHei UI"));
            let old_font = SelectObject(dc, font.into());
            SetBkColor(dc, COLORREF(0x0040E0FF));
            SetTextColor(dc, COLORREF(0x00201008));
            for s in shapes {
                match s.kind.as_str() {
                    "circle" => {
                        let r = (((s.x2 - s.x).abs().max((s.y2 - s.y).abs())) / 2).max(18);
                        let _ = Ellipse(dc, s.x - r, s.y - r, s.x + r, s.y + r);
                    }
                    "arrow" => {
                        let _ = MoveToEx(dc, s.x, s.y, None);
                        let _ = LineTo(dc, s.x2, s.y2);
                        let angle = ((s.y2 - s.y) as f64).atan2((s.x2 - s.x) as f64);
                        for side in [-0.5f64, 0.5] {
                            let len = (thickness * 6) as f64;
                            let _ = MoveToEx(dc, s.x2, s.y2, None);
                            let _ = LineTo(dc, s.x2 - (len * (angle + side).cos()) as i32, s.y2 - (len * (angle + side).sin()) as i32);
                        }
                    }
                    "text" => {}
                    _ => {
                        let _ = Rectangle(dc, s.x.min(s.x2), s.y.min(s.y2), s.x.max(s.x2), s.y.max(s.y2));
                    }
                }
                if !s.text.is_empty() {
                    let label = wide(&format!(" {} ", s.text));
                    let text = &label[..label.len() - 1];
                    let ty = (s.y.min(s.y2) - (h / 45).max(16) - 6).max(0);
                    let tx = if s.kind == "arrow" { s.x } else { s.x.min(s.x2) };
                    let _ = TextOutW(dc, tx, if s.kind == "text" { s.y } else { ty }, text);
                }
            }
            let _ = GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u8, (w as usize) * (h as usize) * 4);
            for p in pixels.chunks_exact_mut(4) {
                p[3] = if p[0] | p[1] | p[2] != 0 { 255 } else { 0 };
            }
            let size = SIZE { cx: w, cy: h };
            let (dst, src) = (POINT { x: sx, y: sy }, POINT { x: 0, y: 0 });
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 235, AlphaFormat: AC_SRC_ALPHA as u8 };
            let updated = UpdateLayeredWindow(hwnd, Some(screen_dc), Some(&dst), Some(&size), Some(dc), Some(&src), COLORREF(0), Some(&blend), ULW_ALPHA);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            SelectObject(dc, old_font);
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(pen.into());
            let _ = DeleteObject(bitmap.into());
            updated.map_err(|e| e.to_string())
        });
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen_dc);
        match drawn.and_then(|r| r) {
            Ok(()) => Ok(hwnd),
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                Err(e)
            }
        }
    }
}
