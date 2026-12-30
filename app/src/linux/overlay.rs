//! 屏幕引导标注与点击光圈：置顶、鼠标穿透的异形窗口（X Shape 扩展）。
use crate::win::{self, R};
use nimbus_core::geom::Point;
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::shape::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::wrapper::ConnectionExt as _;

static CURRENT: AtomicU32 = AtomicU32::new(0);

fn rect(x: i32, y: i32, w: i32, h: i32) -> xproto::Rectangle {
    xproto::Rectangle { x: x as i16, y: y as i16, width: w.max(1) as u16, height: h.max(1) as u16 }
}

fn line(out: &mut Vec<xproto::Rectangle>, a: (i32, i32), b: (i32, i32), t: i32) {
    let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) / 2).max(1);
    for i in 0..=n {
        out.push(rect(a.0 + (b.0 - a.0) * i / n - t / 2, a.1 + (b.1 - a.1) * i / n - t / 2, t, t));
    }
}

fn ellipse(out: &mut Vec<xproto::Rectangle>, cx: i32, cy: i32, rx: i32, ry: i32) {
    for i in 0..180 {
        let a = i as f64 * std::f64::consts::TAU / 180.0;
        out.push(rect(cx + (rx as f64 * a.cos()) as i32 - 2, cy + (ry as f64 * a.sin()) as i32 - 2, 5, 5));
    }
}

/// 建一个只显示给定矩形区域的置顶穿透窗口
fn window(parts: &[xproto::Rectangle], color: u32) -> R<u32> {
    let x = win::x()?;
    let s = win::screen();
    let e = |e: &dyn std::fmt::Display| format!("X11: {e}");
    let id = x.conn.generate_id().map_err(|v| e(&v))?;
    let aux = xproto::CreateWindowAux::new().override_redirect(1).background_pixel(color);
    x.conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, id, x.root, 0, 0, s.w as u16, s.h as u16, 0, xproto::WindowClass::INPUT_OUTPUT, 0, &aux).map_err(|v| e(&v))?;
    x.conn.shape_rectangles(shape::SO::SET, shape::SK::BOUNDING, xproto::ClipOrdering::UNSORTED, id, 0, 0, parts).map_err(|v| e(&v))?;
    x.conn.shape_rectangles(shape::SO::SET, shape::SK::INPUT, xproto::ClipOrdering::UNSORTED, id, 0, 0, &[]).map_err(|v| e(&v))?;
    x.conn.map_window(id).map_err(|v| e(&v))?;
    x.conn.configure_window(id, &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE)).map_err(|v| e(&v))?;
    x.sync()?;
    Ok(id)
}

fn destroy(id: u32) {
    if let Ok(x) = win::x() {
        let _ = x.conn.destroy_window(id);
        let _ = x.conn.sync();
    }
}

pub fn clear() {
    let id = CURRENT.swap(0, Ordering::SeqCst);
    if id != 0 {
        destroy(id);
    }
}

/// 显示标注 `seconds` 秒（2–120）；空列表 = 清除。
pub fn show(shapes: &Value, seconds: u64) -> R<String> {
    let screen = win::screen();
    let list = shapes.as_array().ok_or("shapes must be an array")?;
    let pixel = win::space() == nimbus_core::space::Space::Pixel;
    let px = |v: &Value, len: i32| v.as_f64().map(|n| if pixel { n.clamp(0.0, len as f64) as i32 } else { (n.clamp(0.0, 1000.0) / 1000.0 * len as f64) as i32 });
    let mut parts = Vec::new();
    let mut labels = Vec::new();
    for s in list.iter().take(24) {
        let (Some(x), Some(y)) = (px(&s["x"], screen.w), px(&s["y"], screen.h)) else { return Err("every shape needs x and y".into()) };
        let (x2, y2) = (px(&s["x2"], screen.w).unwrap_or(x + screen.w / 12), px(&s["y2"], screen.h).unwrap_or(y + screen.h / 16));
        let (l, t, w, h) = (x.min(x2), y.min(y2), (x2 - x).abs(), (y2 - y).abs());
        match s["type"].as_str().unwrap_or("rect") {
            "circle" => ellipse(&mut parts, l + w / 2, t + h / 2, w / 2, h / 2),
            "arrow" => {
                line(&mut parts, (x, y), (x2, y2), 5);
                let a = ((y2 - y) as f64).atan2((x2 - x) as f64);
                for d in [2.6f64, -2.6] {
                    line(&mut parts, (x2, y2), (x2 + (22.0 * (a + d).cos()) as i32, y2 + (22.0 * (a + d).sin()) as i32), 5);
                }
            }
            "text" => {}
            _ => parts.extend([rect(l, t, w, 4), rect(l, t + h - 4, w, 4), rect(l, t, 4, h), rect(l + w - 4, t, 4, h)]),
        }
        let text = nimbus_core::text::cut(s["text"].as_str().unwrap_or(""), 80);
        if !text.is_empty() {
            let width = (text.chars().count() as i32 * 12 + 12).min(screen.w);
            let at = (x.min(screen.w - width), (y - 24).max(0));
            parts.push(rect(at.0, at.1, width, 22));
            labels.push((at, text));
        }
    }
    clear();
    if parts.is_empty() {
        return Ok("Annotations cleared".into());
    }
    let id = window(&parts, 0x00FF3B30)?;
    let x = win::x()?;
    if let (Ok(font), Ok(gc)) = (x.conn.generate_id(), x.conn.generate_id()) {
        let unicode = x.conn.open_font(font, b"-misc-fixed-medium-r-normal--18-*-*-*-*-*-iso10646-1").ok().is_some_and(|c| c.check().is_ok());
        if !unicode {
            let _ = x.conn.open_font(font, b"fixed");
        }
        let _ = x.conn.create_gc(gc, id, &xproto::CreateGCAux::new().foreground(0x00FF_FFFF).background(0x00FF_3B30).font(font));
        for ((lx, ly), text) in &labels {
            let chars: Vec<xproto::Char2b> = text.encode_utf16().take(120).map(|u| xproto::Char2b { byte1: (u >> 8) as u8, byte2: u as u8 }).collect();
            let _ = x.conn.image_text16(id, gc, (*lx + 6) as i16, (*ly + 17) as i16, &chars);
        }
        let _ = x.conn.flush();
    }
    CURRENT.store(id, Ordering::SeqCst);
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(seconds.clamp(2, 120)));
        if CURRENT.compare_exchange(id, 0, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            destroy(id);
        }
    });
    Ok(format!("Showing {} mark(s) to the user", list.len().min(24)))
}

pub fn pulse(p: Point) {
    std::thread::spawn(move || {
        let mut parts = Vec::new();
        ellipse(&mut parts, p.x, p.y, 16, 16);
        if let Ok(id) = window(&parts, 0x000A84FF) {
            std::thread::sleep(Duration::from_millis(160));
            destroy(id);
        }
    });
}
