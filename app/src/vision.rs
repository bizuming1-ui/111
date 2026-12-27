//! 截图编码、放大标尺、实时画面线程。
use crate::win::{self, Frame, R};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use nimbus_core::geom::{Point, Rect, px_to_norm};
use nimbus_core::image::{change_ratio, mark_cursor, resize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn jpeg(f: &Frame, quality: u8) -> R<String> {
    let (Ok(w), Ok(h)) = (u16::try_from(f.w), u16::try_from(f.h)) else {
        return Err(format!("Image {}x{} is too large to encode", f.w, f.h));
    };
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, quality);
    // 高画质时不做色度抽样：彩色小字与细图标更清楚
    enc.set_sampling_factor(if quality >= 85 { jpeg_encoder::SamplingFactor::F_1_1 } else { jpeg_encoder::SamplingFactor::F_2_2 });
    enc.encode(&f.bgra, w, h, jpeg_encoder::ColorType::Bgra).map_err(|e| e.to_string())?;
    Ok(B64.encode(out))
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

/// 翻译官用的帧：720p 档（官方推荐分辨率），一次编码即可满足 256 KB 上限，上传与推理都更快。
pub fn translator_jpeg(f: &Frame) -> Option<String> {
    let width = 1280.min(f.w);
    let s = marked(scaled(f, width));
    let data = jpeg(&s, 70).ok()?;
    if data.len() <= 262_000 { Some(data) } else { realtime_jpeg(&s) }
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

/// (模型图, 缩略图)
pub fn screenshot(raw: &Frame, max_w: i32, max_h: i32) -> R<(String, String)> {
    let f = marked(raw.clone());
    let width = (max_w as i64).min(f.w as i64 * max_h as i64 / f.h as i64).min(f.w as i64) as i32;
    let full = if width >= f.w { f } else { scaled(&f, width) };
    // 缩略图与大图并行编码
    std::thread::scope(|s| {
        let thumb = s.spawn(|| jpeg(&scaled(&full, 560), 62));
        let model = model_jpeg(&full)?;
        Ok((model, thumb.join().unwrap_or_else(|_| Err("thumbnail encoding failed".into()))?))
    })
}

/// 实时接口单帧：最高 1080p、Base64 ≤ 256KB；同一宽度先降画质。
pub fn realtime_jpeg(f: &Frame) -> Option<String> {
    let top = (f.w as i64).min(1920).min(f.w as i64 * 1080 / f.h as i64) as i32;
    let widths = std::iter::once(top).chain([1600, 1366, 1280, 960].into_iter().filter(|w| *w < top));
    for w in widths {
        let s = scaled(f, w);
        for q in [85, 72, 60, 50, 40] {
            let data = jpeg(&s, q).ok()?;
            if data.len() <= 262_000 {
                return Some(data);
            }
        }
    }
    None
}

pub fn realtime_frame() -> Option<String> {
    realtime_jpeg(&marked(grab().ok()?))
}

/// 放大图：原始分辨率截取，最多放大 4 倍，外侧刻度为全屏 0-1000 坐标。返回 (图, 区域)。
pub fn zoom(x1: f64, y1: f64, x2: f64, y2: f64) -> R<(String, Rect)> {
    let screen = win::screen();
    let a = nimbus_core::geom::norm_to_px(screen, x1.min(x2), y1.min(y2));
    let z = nimbus_core::geom::norm_to_px(screen, x1.max(x2), y1.max(y2));
    let region = Rect::new(a.x, a.y, z.x - a.x + 1, z.y - a.y + 1);
    if region.w < 8 || region.h < 8 {
        return Err("Zoom region too small".into());
    }
    let raw = win::capture(region)?;
    let scale = 4f64.min(2048.0 / region.w as f64).min(1536.0 / region.h as f64);
    let (w, h) = ((region.w as f64 * scale) as i32, (region.h as f64 * scale) as i32);
    let img = resize(&raw.bgra, raw.w as usize, raw.h as usize, w as usize, h as usize);
    let (left, top) = (46, 24);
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
        labels.push(((x - 14).min(canvas.w - 36), 2, format!("{:.0}", px_to_norm(screen, Point { x: px, y: 0 }).0)));
        lines.push((x, top - 7, x, top));
        let py = region.y + (region.h - 1) * i / parts;
        let y = top + (h - 1) * i / parts;
        labels.push((2, (y - 8).min(canvas.h - 16), format!("{:.0}", px_to_norm(screen, Point { x: 0, y: py }).1)));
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
    pub paused: bool,
    pub viewed: Option<Instant>,
    pub seq: u64,
    pub sent: u64,
    pub change: f64,
    pub full: String,
    pub thumb: String,
    pub at: Option<Instant>,
    pub keyframes: Vec<String>,
}

pub type Live = Arc<Mutex<LiveData>>;

/// 有人在看或任务执行时才截屏；任务中画面明显变化时保留关键帧。
pub fn start_live(live: Live) {
    std::thread::spawn(move || {
        let mut previous: Option<Frame> = None;
        let mut last_key = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let (active, viewed) = {
                let l = live.lock().unwrap();
                (l.active && !l.paused, l.viewed.is_some_and(|v| v.elapsed() < Duration::from_secs(3)))
            };
            if !active && !viewed {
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
            let thumb_frame = scaled(&raw, 560);
            let thumb = jpeg(&thumb_frame, 60).unwrap_or_default();
            let full = if viewed { jpeg(&scaled(&raw, 1600), 75).unwrap_or_default() } else { String::new() };
            let key = if active && change > 0.08 && last_key.elapsed() > Duration::from_millis(600) {
                last_key = Instant::now();
                jpeg(&scaled(&raw, 1280), 70).ok()
            } else {
                None
            };
            let mut l = live.lock().unwrap();
            l.seq += 1;
            l.change = change;
            l.thumb = thumb;
            l.full = full;
            l.at = Some(Instant::now());
            if active {
                l.sent += 1;
            }
            if let Some(k) = key {
                l.keyframes.push(k);
                let excess = l.keyframes.len().saturating_sub(3);
                l.keyframes.drain(..excess);
            }
        }
    });
}
