//! 截图编码、放大标尺、实时画面线程。
use crate::win::{self, Frame, R};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use nimbus_core::geom::{Point, Rect};
use nimbus_core::space::{Space, ZOOM_LEFT, ZOOM_TOP, zoom_scale};
use nimbus_core::image::{change_ratio, mark_crosshair, mark_cursor, resize, upload_size_within, HI_RES_PIXELS, UPLOAD_PIXELS};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 高画质时不做色度抽样：彩色小字与细图标更清楚。大图多核编码（nimbus_core::pjpeg），解码像素与单线程一致。
pub fn jpeg_bytes(f: &Frame, quality: u8) -> R<Vec<u8>> {
    let valid = f.w > 0 && f.h > 0 && f.w <= 0xFFFF && f.h <= 0xFFFF && f.bgra.len() >= f.w as usize * f.h as usize * 4;
    if !valid {
        return Err(format!("Image {}x{} cannot be encoded", f.w, f.h));
    }
    let (w, h) = (f.w as usize, f.h as usize);
    let strip = |top: usize, rows: usize| encode_one(&f.bgra[top * w * 4..(top + rows) * w * 4], f.w, rows as i32, quality).ok();
    match nimbus_core::pjpeg::encode(w, h, quality >= 85, nimbus_core::pjpeg::threads(), strip) {
        Some(out) => Ok(out),
        None => encode_one(&f.bgra, f.w, f.h, quality),
    }
}

#[cfg(windows)]
fn encode_one(bgra: &[u8], w: i32, h: i32, quality: u8) -> R<Vec<u8>> {
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, quality);
    enc.set_sampling_factor(if quality >= 85 { jpeg_encoder::SamplingFactor::F_1_1 } else { jpeg_encoder::SamplingFactor::F_2_2 });
    enc.encode(bgra, w as u16, h as u16, jpeg_encoder::ColorType::Bgra).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Linux：C++ + libjpeg-turbo（app/native/jpeg.cpp），画质参数与上面相同
#[cfg(not(windows))]
fn encode_one(bgra: &[u8], w: i32, h: i32, quality: u8) -> R<Vec<u8>> {
    unsafe extern "C" {
        fn nb_jpeg_bound(width: i32, height: i32, full_chroma: i32) -> usize;
        fn nb_jpeg_encode(bgra: *const u8, width: i32, height: i32, quality: i32, full_chroma: i32, out: *mut u8, capacity: usize) -> usize;
    }
    assert!(w > 0 && h > 0 && bgra.len() >= w as usize * h as usize * 4);
    let full = i32::from(quality >= 85);
    // SAFETY: 尺寸与缓冲区长度已核对；输出容量由 libjpeg-turbo 给出
    unsafe {
        let capacity = nb_jpeg_bound(w, h, full);
        let mut out: Vec<u8> = Vec::with_capacity(capacity);
        let n = nb_jpeg_encode(bgra.as_ptr(), w, h, quality.clamp(1, 100) as i32, full, out.as_mut_ptr(), capacity);
        if n == 0 || n > capacity {
            return Err("JPEG encoding failed".into());
        }
        out.set_len(n);
        Ok(out)
    }
}

#[cfg(all(test, not(windows)))]
mod jpeg_tests {
    use super::*;

    fn pixels(jpeg: &[u8]) -> Vec<u8> {
        jpeg_decoder::Decoder::new(jpeg).decode().expect("decodable")
    }

    #[test]
    fn cached_libjpeg_turbo_output_decodes_identically() {
        let (w, h) = (1920i32, 1080i32);
        let mut bgra: Vec<u8> = (0..w * h * 4).map(|i: i32| ((i / 7) ^ (i / 1013)) as u8).collect();
        for step in 0..3u8 {
            bgra[(w * 4 * 500 + 80) as usize] = step * 90;
            let f = Frame { w, h, bgra: bgra.clone().into() };
            let got = B64.decode(jpeg_incremental(&f, 80).unwrap()).unwrap();
            assert!(pixels(&got) == pixels(&encode_one(&f.bgra, w, h, 80).unwrap()), "step {step}");
        }
    }

    #[test]
    #[ignore = "timing"]
    fn bench_incremental_jpeg() {
        let (w, h) = (1920i32, 1080i32);
        // 类似界面的画面：色块 + 文字状条纹
        let mut bgra: Vec<u8> = (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); let v = if y % 22 < 12 && (x * 7 + y * 3) % 11 < 4 { 40 } else { 235 - ((x / 320) * 9) as u8 }; [v, v, v, 255] }).collect();
        let (mut plain, mut cached) = (Duration::MAX, Duration::MAX);
        for step in 0..30u8 {
            // 每步改一个按钮大小的区域
            for y in 500..540 {
                bgra[(y * w + 900) as usize * 4..(y * w + 1020) as usize * 4].fill(step.wrapping_mul(8));
            }
            let f = Frame { w, h, bgra: bgra.clone().into() };
            let t = Instant::now();
            std::hint::black_box(jpeg(&f, 80).unwrap());
            plain = plain.min(t.elapsed());
            let t = Instant::now();
            std::hint::black_box(jpeg_incremental(&f, 80).unwrap());
            if step > 0 {
                cached = cached.min(t.elapsed());
            }
        }
        println!("1920x1080 q80, one button changed: full encode {plain:?}, incremental {cached:?}");
    }

    #[test]
    fn parallel_libjpeg_turbo_output_decodes_identically() {
        for (w, h) in [(1920, 1080), (1601, 901)] {
            let bgra: Vec<u8> = (0..w * h * 4).map(|i: i32| ((i / 7) ^ (i / 1013)) as u8).collect();
            let f = Frame { w, h, bgra: bgra.into() };
            for q in [60, 80, 85, 92] {
                assert!(pixels(&jpeg_bytes(&f, q).unwrap()) == pixels(&encode_one(&f.bgra, w, h, q).unwrap()), "{w}x{h} q{q}");
            }
        }
    }
}

/// 发给模型的整屏图：与上一张相比没变的条带不再重编（只用于这一条序列，免得别的图把缓存冲掉）。
fn jpeg_incremental(f: &Frame, quality: u8) -> R<String> {
    static CACHE: Mutex<Option<nimbus_core::pjpeg::Cache>> = Mutex::new(None);
    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_default();
    let (w, h) = (f.w.max(0) as usize, f.h.max(0) as usize);
    let strip = |top: usize, rows: usize| encode_one(&f.bgra[top * w * 4..(top + rows) * w * 4], f.w, rows as i32, quality).ok();
    match nimbus_core::pjpeg::encode_cached(cache, &f.bgra, w, h, quality, quality >= 85, nimbus_core::pjpeg::threads(), strip) {
        Some(out) => Ok(B64.encode(out)),
        None => jpeg(f, quality),
    }
}

pub fn jpeg(f: &Frame, quality: u8) -> R<String> {
    Ok(B64.encode(jpeg_bytes(f, quality)?))
}

pub fn scaled(f: &Frame, width: i32) -> Frame {
    if width >= f.w {
        return f.clone();
    }
    let h = ((f.h as i64 * width as i64) / f.w as i64).max(1) as i32;
    Frame { w: width, h, bgra: resize(&f.bgra, f.w as usize, f.h as usize, width as usize, h as usize).into() }
}

/// 主屏原始像素（不带任何标记，供复核用）。
pub fn grab() -> R<Frame> {
    crate::capture::screen()
}

/// 连点复核用：返回包含 `area` 的画面，以及这张画面在屏幕上的位置。
/// Linux 只抓这一小块（不到 0.2 ms）；Windows 的 DXGI 整帧本来就是增量复用，照旧返回整屏。
pub fn grab_around(area: Rect) -> R<(Frame, Rect)> {
    let screen = win::screen();
    if cfg!(windows) {
        let frame = grab()?;
        let whole = Rect::new(0, 0, frame.w, frame.h);
        return Ok((frame, whole));
    }
    let frame = win::capture(Rect::new(screen.x + area.x, screen.y + area.y, area.w, area.h))?;
    Ok((frame, area))
}

static SHARED: std::sync::Mutex<Option<(Instant, Arc<Frame>)>> = std::sync::Mutex::new(None);

/// 后台消费者（录像、实时画面、翻译官送帧）共用的画面：`max_age` 内抓过就直接复用。
/// 持锁抓取，让同时到来的请求合并成一次整屏复制。点击复核与稳定判定仍用 `grab()` 实时抓。
pub fn recent(max_age: Duration) -> R<Arc<Frame>> {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, f)) = shared.as_ref()
        && at.elapsed() <= max_age
    {
        return Ok(f.clone());
    }
    let taken = Instant::now();
    let f = Arc::new(grab()?);
    *shared = Some((taken, f.clone()));
    Ok(f)
}

/// 发给模型的当前画面（带光标标记与上次点击的红十字）与界面日志缩略图。缩略图从缩小后的画面再缩，整屏只扫一遍。
/// 缩放到 Qwen 的上传像素预算（默认约 2.6 MP，高清模式到 4K），避免服务端二次缩放；坐标是归一化的，不受影响。
pub fn model_view(raw: &Frame, width: i32, quality: u8, grid: bool, click: Option<Point>, original: bool, hi_res: bool) -> R<(String, String)> {
    // 原图模式（像素坐标系）且无需缩小：一个像素都不改，模型坐标与图片像素一一对应
    let (w, h) = if original && width >= raw.w { (raw.w, raw.h) } else { upload_size_within(raw.w, raw.h, width, if hi_res { HI_RES_PIXELS } else { UPLOAD_PIXELS }) };
    let small = if (w, h) == (raw.w, raw.h) { raw.clone() } else { Frame { w, h, bgra: resize(&raw.bgra, raw.w as usize, raw.h as usize, w as usize, h as usize).into() } };
    // 缩略图与上传图并行编码，早几毫秒发出请求
    std::thread::scope(|s| {
        let preview = small.clone();
        let thumb = s.spawn(move || jpeg(&scaled(&preview, 560), 60));
        let mut shown = marked(small);
        if let Some(p) = click {
            let s = win::screen();
            let (x, y) = ((p.x - s.x) as i64 * shown.w as i64 / s.w.max(1) as i64, (p.y - s.y) as i64 * shown.h as i64 / s.h.max(1) as i64);
            let (w, h) = (shown.w, shown.h);
            mark_crosshair(Arc::make_mut(&mut shown.bgra).as_mut_slice(), w, h, x as i32, y as i32);
        }
        if grid {
            ruler(&mut shown);
        }
        let image = jpeg_incremental(&shown, quality)?;
        Ok((image, thumb.join().map_err(|_| "thumbnail thread failed")??))
    })
}

/// 顶边与左边的坐标刻度（原图像素或 0-1000），帮助模型给出准确坐标。
fn ruler(f: &mut Frame) {
    let screen = win::screen();
    let (xmax, ymax) = match win::space() {
        Space::Pixel => (screen.w, screen.h),
        Space::Norm => (1000, 1000),
    };
    let (mut labels, mut lines) = (Vec::new(), Vec::new());
    for i in 1..10 {
        let (x, y) = (f.w * i / 10, f.h * i / 10);
        lines.push((x, 0, x, 6));
        lines.push((0, y, 6, y));
        labels.push((x - 12, 7, (xmax * i / 10).to_string()));
        labels.push((8, y - 8, (ymax * i / 10).to_string()));
    }
    win::draw_labels(f, &labels, &lines);
}

fn marked(mut f: Frame) -> Frame {
    let p = win::cursor();
    let s = win::screen();
    // 缩小后的画面按比例换算光标位置
    let at = |v: i32, len: i32, full: i32| (v as i64 * len as i64 / full.max(1) as i64) as i32;
    mark_cursor(Arc::make_mut(&mut f.bgra).as_mut_slice(), f.w, f.h, at(p.x - s.x, f.w, s.w), at(p.y - s.y, f.h, s.h));
    f
}

/// 控制上传体积：Base64 超过约 3 MB 时先降质量，再缩小（坐标是归一化的，不受影响）。
fn model_jpeg(f: &Frame) -> R<String> {
    let mut quality = 90;
    let mut current = std::borrow::Cow::Borrowed(f);
    loop {
        let data = jpeg(&current, quality)?;
        if data.len() <= 3_000_000 || current.w <= 640 {
            return Ok(data);
        }
        if quality > 66 {
            quality -= 8;
        } else {
            current = std::borrow::Cow::Owned(scaled(&current, current.w * 85 / 100));
        }
    }
}

/// 放大图：原始分辨率截取，最多放大 4 倍，外侧刻度为全屏模型坐标（原图像素或 0-1000）。返回 (图, 区域)。
pub fn zoom(x1: f64, y1: f64, x2: f64, y2: f64) -> R<(String, Rect)> {
    let screen = win::screen();
    let space = win::space();
    let a = space.to_screen(screen, x1.min(x2), y1.min(y2));
    let z = space.to_screen(screen, x1.max(x2), y1.max(y2));
    let region = Rect::new(a.x, a.y, z.x - a.x + 1, z.y - a.y + 1);
    if region.w < 8 || region.h < 8 {
        return Err("Zoom region too small".into());
    }
    let raw = win::capture(region)?;
    let scale = zoom_scale(region);
    let (w, h) = ((region.w as f64 * scale) as i32, (region.h as f64 * scale) as i32);
    let img = resize(&raw.bgra, raw.w as usize, raw.h as usize, w as usize, h as usize);
    let (left, top) = (ZOOM_LEFT, ZOOM_TOP);
    let (cw, ch) = (w + left, h + top);
    let mut pixels = vec![0u8; (cw * ch * 4) as usize];
    for y in 0..h {
        let src = (y * w * 4) as usize;
        let dst = (((y + top) * cw + left) * 4) as usize;
        pixels[dst..dst + (w * 4) as usize].copy_from_slice(&img[src..src + (w * 4) as usize]);
    }
    let mut canvas = Frame { w: cw, h: ch, bgra: pixels.into() };
    let (mut labels, mut lines) = (Vec::new(), Vec::new());
    let parts = 5;
    for i in 0..=parts {
        let px = region.x + (region.w - 1) * i / parts;
        let x = left + (w - 1) * i / parts;
        labels.push(((x - 14).min(canvas.w - 36), 2, format!("{:.0}", space.from_screen(screen, Point { x: px, y: 0 }).0)));
        lines.push((x, top - 7, x, top));
        let py = region.y + (region.h - 1) * i / parts;
        let y = top + (h - 1) * i / parts;
        labels.push((2, (y - 8).min(canvas.h - 16), format!("{:.0}", space.from_screen(screen, Point { x: 0, y: py }).1)));
        lines.push((left - 7, y, left, y));
    }
    win::draw_labels(&mut canvas, &labels, &lines);
    Ok((model_jpeg(&canvas)?, region))
}

/// 界面稳定判定用的低分辨率帧。DXGI 报告画面没变时直接复用上一张，不再缩放整屏。
pub fn small_frame() -> Option<Frame> {
    static LAST: Mutex<Option<(u64, Frame)>> = Mutex::new(None);
    let generation = crate::capture::poll();
    if let Some(g) = generation
        && let Some((at, f)) = LAST.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        && *at == g
    {
        return Some(f.clone());
    }
    let frame = scaled(&grab().ok()?, 480);
    if let Some(g) = generation {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((g, frame.clone()));
    }
    Some(frame)
}

#[derive(Default)]
pub struct LiveData {
    pub active: bool,
    pub viewed: Option<Instant>,
    pub seq: u64,
    pub change: f64,
    pub full: String,
    pub thumb: String,
    pub at: Option<Instant>,
}

pub type Live = Arc<Mutex<LiveData>>;

/// 只在界面有人看时才截屏编码：任务执行中无人观看不再白白耗 CPU。
pub fn start_live(live: Live) {
    std::thread::spawn(move || {
        let mut previous: Option<Frame> = None;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let viewed = live.lock().unwrap().viewed.is_some_and(|v| v.elapsed() < Duration::from_secs(3));
            if !viewed {
                previous = None;
                continue;
            }
            let Ok(raw) = recent(Duration::from_millis(200)) else { continue };
            let small = scaled(&raw, 480);
            let change = previous.as_ref().map_or(1.0, |p| change_ratio(&p.bgra, &small.bgra, 24));
            if previous.is_some() && change < 0.001 {
                continue;
            }
            previous = Some(small);
            let thumb = jpeg(&scaled(&raw, 560), 60).unwrap_or_default();
            let full = jpeg(&scaled(&raw, 1600), 75).unwrap_or_default();
            let mut l = live.lock().unwrap();
            l.seq += 1;
            l.change = change;
            l.thumb = thumb;
            l.full = full;
            l.at = Some(Instant::now());
        }
    });
}
