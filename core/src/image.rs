//! 图像处理（BGRA）。
/// 面积平均缩放：缩小时比双三次更能保住细文字的笔画。
/// 大图按行分给多个线程，逐行独立计算，输出与单线程逐字节一致。
pub fn resize(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    // 缩小大图时可交给外部加速器（GPU）；它返回 false 就走 CPU
    if let Some(accelerate) = ACCELERATOR.get()
        && dw <= sw
        && dh <= sh
        && (dw, dh) != (sw, sh)
    {
        let mut out = vec![0u8; dw * dh * 4];
        if accelerate(src, (sw, sh), (dw, dh), &mut out) {
            return out;
        }
    }
    resize_cpu(src, sw, sh, dw, dh)
}

/// 加速器签名：(源像素, 源尺寸, 目标尺寸, 输出) → 是否完成
pub type Accelerator = fn(&[u8], (usize, usize), (usize, usize), &mut [u8]) -> bool;
static ACCELERATOR: std::sync::OnceLock<Accelerator> = std::sync::OnceLock::new();

pub fn set_accelerator(f: Accelerator) {
    let _ = ACCELERATOR.set(f);
}

/// CPU 路径（多线程 + C++ SIMD）
pub fn resize_cpu(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0u8; dw * dh * 4];
    let threads = threads(sw * sh);
    if threads < 2 || dh < threads {
        resize_rows(src, (sw, sh), (dw, dh), 0, &mut out);
    } else {
        let rows = dh.div_ceil(threads);
        std::thread::scope(|s| {
            for (i, band) in out.chunks_mut(rows * dw * 4).enumerate() {
                s.spawn(move || resize_rows(src, (sw, sh), (dw, dh), i * rows, band));
            }
        });
    }
    out
}

/// 小图开线程不划算。
fn threads(source_pixels: usize) -> usize {
    if source_pixels < 500_000 {
        return 1;
    }
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(8)))
}

// C++ 内核（core/native/pixels.cpp）
unsafe extern "C" {
    fn nb_resize_area_rows(src: *const u8, sw: usize, sh: usize, dw: usize, dh: usize, top: usize, rows: usize, out: *mut u8);
    fn nb_count_changed(a: *const u8, b: *const u8, len: usize, threshold: u8) -> usize;
    fn nb_simd_name() -> *const std::ffi::c_char;
}

/// 本机实际启用的指令集
pub fn simd_name() -> &'static str {
    // C++ 端返回静态字符串
    unsafe { std::ffi::CStr::from_ptr(nb_simd_name()) }.to_str().unwrap_or("?")
}

/// 计算目标图中从 `top` 行开始、填满 `out` 的那些行。
fn resize_rows(src: &[u8], (sw, sh): (usize, usize), (dw, dh): (usize, usize), top: usize, out: &mut [u8]) {
    if dw > sw || dh > sh {
        let rows = out.chunks_exact_mut(dw * 4).enumerate().map(|(i, row)| (top + i, row));
        // 放大：双线性
        for (y, row) in rows {
            let fy = ((y as f32 + 0.5) * sh as f32 / dh as f32 - 0.5).max(0.0);
            let (y0, ty) = (fy as usize, fy.fract());
            let y1 = (y0 + 1).min(sh - 1);
            for x in 0..dw {
                let fx = ((x as f32 + 0.5) * sw as f32 / dw as f32 - 0.5).max(0.0);
                let (x0, tx) = (fx as usize, fx.fract());
                let x1 = (x0 + 1).min(sw - 1);
                for c in 0..4 {
                    let g = |xx: usize, yy: usize| src[(yy * sw + xx) * 4 + c] as f32;
                    let v = (g(x0, y0) * (1.0 - tx) + g(x1, y0) * tx) * (1.0 - ty) + (g(x0, y1) * (1.0 - tx) + g(x1, y1) * tx) * ty;
                    row[x * 4 + c] = v.round() as u8;
                }
            }
        }
        return;
    }
    let rows = out.len() / (dw * 4).max(1);
    // C++ 按指针读写：先在安全侧确认边界
    assert!(src.len() >= sw * sh * 4 && top + rows <= dh, "resize out of bounds");
    unsafe { nb_resize_area_rows(src.as_ptr(), sw, sh, dw, dh, top, rows, out.as_mut_ptr()) };
}

/// 抽样判断画面中纯黑像素的占比（DXGI 尚未填充的首帧是全黑的）。
pub fn blank_ratio(bgra: &[u8]) -> f64 {
    let (mut blank, mut total) = (0usize, 0usize);
    for p in bgra.chunks_exact(4).step_by(97) {
        total += 1;
        blank += (p[0] == 0 && p[1] == 0 && p[2] == 0) as usize;
    }
    if total == 0 { 1.0 } else { blank as f64 / total as f64 }
}

/// 任一颜色通道差值超过 `threshold` 的像素个数（两段等长 BGRA）。
pub fn changed_pixels(a: &[u8], b: &[u8], threshold: u8) -> usize {
    let len = a.len().min(b.len()) / 4 * 4;
    // SAFETY: 两个指针都至少有 len 字节
    unsafe { nb_count_changed(a.as_ptr(), b.as_ptr(), len, threshold) }
}

/// 明显变化的像素占比（任一通道差值超过阈值）。尺寸不同返回 -1。
pub fn change_ratio(a: &[u8], b: &[u8], threshold: u8) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let count = unsafe { nb_count_changed(a.as_ptr(), b.as_ptr(), a.len(), threshold) };
    count as f64 / (a.len() / 4) as f64
}

/// 鼠标位置标记：四段短刻线，中心留空，绝不盖住正下方的小目标（原版红圈会遮挡）。
pub fn mark_cursor(img: &mut [u8], w: i32, h: i32, x: i32, y: i32) {
    let k = (h / 1080).max(1);
    let mut put = |px: i32, py: i32| {
        if px >= 0 && py >= 0 && px < w && py < h {
            let o = ((py * w + px) * 4) as usize;
            img[o..o + 3].copy_from_slice(&[48, 59, 255]);
        }
    };
    for d in 14 * k..24 * k {
        for t in -k..=k {
            put(x + d, y + t);
            put(x - d, y + t);
            put(x + t, y + d);
            put(x + t, y - d);
        }
    }
}

/// 在 BGRA 画面上画空心红十字（AirCue 的落点复核标记）：中心留空，不遮住目标本身。
pub fn mark_crosshair(bgra: &mut [u8], w: i32, h: i32, x: i32, y: i32) {
    if x < 0 || y < 0 || x >= w || y >= h || bgra.len() < (w as usize) * (h as usize) * 4 {
        return;
    }
    let mut dot = |px: i32, py: i32| {
        if px >= 0 && py >= 0 && px < w && py < h {
            let i = ((py * w + px) * 4) as usize;
            bgra[i..i + 4].copy_from_slice(&[0, 0, 255, 255]);
        }
    };
    for d in 5..=14 {
        for t in 0..2 {
            dot(x + d, y + t);
            dot(x - d, y + t);
            dot(x + t, y + d);
            dot(x + t, y - d);
        }
    }
}

#[cfg(test)]
mod marker_tests {
    use super::*;

    #[test]
    fn crosshair_leaves_the_centre_and_stays_in_bounds() {
        let mut p = vec![0u8; 40 * 40 * 4];
        mark_crosshair(&mut p, 40, 40, 20, 20);
        let at = |x: usize, y: usize| p[(y * 40 + x) * 4 + 2];
        assert_eq!((at(20, 20), at(30, 20), at(20, 8)), (0, 255, 255));
        mark_crosshair(&mut p, 40, 40, 0, 39);
        mark_crosshair(&mut p, 40, 40, 100, 100);
        
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn parallel_resize_matches_single_thread() {
        let (sw, sh) = (2560, 1600);
        let src: Vec<u8> = (0..sw * sh * 4).map(|i: usize| (i.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
        for (dw, dh) in [(1920, 1200), (1024, 640), (560, 350), (480, 300), (2600, 1625)] {
            let mut serial = vec![0u8; dw * dh * 4];
            resize_rows(&src, (sw, sh), (dw, dh), 0, &mut serial);
            assert!(serial == resize(&src, sw, sh, dw, dh), "{dw}x{dh}");
        }
    }

    #[test]
    fn block_compare_matches_the_per_pixel_definition() {
        let a: Vec<u8> = (0..4 * 1000usize).map(|i| (i * 7) as u8).collect();
        for step in [1, 3, 17, 251, 5000] {
            let mut b = a.clone();
            b.iter_mut().step_by(step).for_each(|v| *v = v.wrapping_add(40));
            let naive = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| (0..3).any(|i| p[i].abs_diff(q[i]) > 24)).count();
            assert_eq!(change_ratio(&a, &b, 24), naive as f64 / 1000.0, "step {step}");
        }
    }

    #[test]
    fn native_resize_equals_the_box_average_definition() {
        for (sw, sh, dw, dh) in [(1600, 900, 1024, 576), (37, 23, 36, 22), (1921, 1081, 480, 270), (64, 700, 3, 2), (5, 5, 1, 1), (333, 221, 333, 100), (2, 600, 1, 1)] {
            let src: Vec<u8> = (0..sw * sh * 4usize).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
            let mut want = vec![255u8; dw * dh * 4];
            for y in 0..dh {
                let (y0, y1) = (y * sh / dh, ((y + 1) * sh / dh).max(y * sh / dh + 1));
                for x in 0..dw {
                    let (x0, x1) = (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1));
                    for c in 0..3 {
                        let sum: u64 = (y0..y1).flat_map(|yy| (x0..x1).map(move |xx| (yy, xx))).map(|(yy, xx)| u64::from(src[(yy * sw + xx) * 4 + c])).sum();
                        want[(y * dw + x) * 4 + c] = (sum / ((y1 - y0) * (x1 - x0)) as u64) as u8;
                    }
                }
            }
            assert!(resize(&src, sw, sh, dw, dh) == want, "{sw}x{sh}->{dw}x{dh}");
        }
    }

    #[test]
    fn native_change_count_handles_every_tail_length_and_threshold() {
        for len in (0..300).chain([4096, 4100]) {
            let a: Vec<u8> = (0..len).map(|i: usize| (i * 37) as u8).collect();
            let b: Vec<u8> = a.iter().enumerate().map(|(i, v)| if i % 5 == 0 { v.wrapping_add((i % 61) as u8) } else { *v }).collect();
            for t in [0u8, 1, 24, 60, 255] {
                let want = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| (0..3).any(|i| p[i].abs_diff(q[i]) > t)).count();
                assert_eq!(unsafe { nb_count_changed(a.as_ptr(), b.as_ptr(), len, t) }, want, "len {len} t {t}");
            }
        }
    }

    /// cargo test --release -p nimbus-core bench_ -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_change_ratio() {
        let a: Vec<u8> = (0..480 * 300 * 4usize).map(|i| i as u8).collect();
        let mut b = a.clone();
        b[..4000].fill(0);
        let naive = |a: &[u8], b: &[u8]| a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| (0..3).any(|i| p[i].abs_diff(q[i]) > 24)).count();
        let t = std::time::Instant::now();
        for _ in 0..2000 {
            std::hint::black_box(naive(std::hint::black_box(&a), std::hint::black_box(&b)));
        }
        let old = t.elapsed() / 2000;
        let t = std::time::Instant::now();
        for _ in 0..2000 {
            std::hint::black_box(change_ratio(std::hint::black_box(&a), std::hint::black_box(&b), 24));
        }
        println!("change_ratio 480x300: per-pixel {old:?}, block {:?}", t.elapsed() / 2000);
    }

    /// cargo test --release -p nimbus-core bench_ -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_resize() {
        let (sw, sh) = (2560, 1600);
        let src: Vec<u8> = (0..sw * sh * 4).map(|i: usize| i as u8).collect();
        for (dw, dh) in [(1024, 640), (560, 350), (480, 300)] {
            let mut out = vec![0u8; dw * dh * 4];
            let t = std::time::Instant::now();
            for _ in 0..40 {
                resize_rows(std::hint::black_box(&src), (sw, sh), (dw, dh), 0, &mut out);
            }
            let serial = t.elapsed() / 40;
            let t = std::time::Instant::now();
            for _ in 0..40 {
                std::hint::black_box(resize(std::hint::black_box(&src), sw, sh, dw, dh));
            }
            println!("resize {sw}x{sh}->{dw}x{dh}: single {serial:?}, parallel {:?} ({} threads)", t.elapsed() / 40, threads(sw * sh));
        }
    }
}

/// 上传截图的像素预算：qwen3.8-flash 默认 `max_pixels` = 2621440（每 32×32 像素 1 个视觉 Token）。
/// 1920×1080 原生发送；更大的屏幕本地用面积平均法缩到预算内，细文字比交给服务端缩放更可控。
pub const UPLOAD_PIXELS: f64 = 2_621_440.0;
/// 高清模式（`vl_high_resolution_images`）下允许到 4K 原图
pub const HI_RES_PIXELS: f64 = 3840.0 * 2160.0;

/// 上传尺寸：宽度不超过 `max_width` 且总像素不超过默认预算，保持长宽比。
pub fn upload_size(w: i32, h: i32, max_width: i32) -> (i32, i32) {
    upload_size_within(w, h, max_width, UPLOAD_PIXELS)
}

pub fn upload_size_within(w: i32, h: i32, max_width: i32, pixels: f64) -> (i32, i32) {
    let (w, h) = (w.max(1), h.max(1));
    let scale = (pixels / (w as f64 * h as f64)).sqrt().min(max_width.max(32) as f64 / w as f64);
    if scale >= 1.0 {
        return (w, h);
    }
    let nw = ((w as f64 * scale) as i32 / 2 * 2).max(32);
    (nw, ((h as i64 * nw as i64 + w as i64 / 2) / w as i64).max(1) as i32)
}

#[cfg(test)]
mod server_tests {
    use super::*;

    #[test]
    fn upload_size_respects_the_qwen_pixel_budget() {
        assert_eq!(upload_size(1280, 720, 2560), (1280, 720));
        assert_eq!(upload_size(1920, 1080, 2560), (1920, 1080));
        assert_eq!(upload_size_within(3840, 2160, 3840, HI_RES_PIXELS), (3840, 2160));
        for (w, h) in [(2560, 1440), (2560, 1600), (3840, 2160)] {
            let (a, b) = upload_size(w, h, 2560);
            assert!((a as f64) * (b as f64) <= UPLOAD_PIXELS * 1.001 && a < w, "{a}x{b}");
            assert!((a as f64 / b as f64 - w as f64 / h as f64).abs() < 0.01);
        }
        assert_eq!(upload_size(1920, 1080, 1024), (1024, 576));
    }
}
