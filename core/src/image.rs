//! 图像处理（BGRA）。
/// 面积平均缩放：缩小时比双三次更能保住细文字的笔画。
/// 大图按行分给多个线程，逐行独立计算，输出与单线程逐字节一致。
pub fn resize(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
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

/// 小图开线程不划算；浏览器（WASM）没有线程。
fn threads(source_pixels: usize) -> usize {
    if cfg!(target_arch = "wasm32") || source_pixels < 500_000 {
        return 1;
    }
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(8)))
}

/// 计算目标图中从 `top` 行开始、填满 `out` 的那些行。
fn resize_rows(src: &[u8], (sw, sh): (usize, usize), (dw, dh): (usize, usize), top: usize, out: &mut [u8]) {
    let rows = out.chunks_exact_mut(dw * 4).enumerate().map(|(i, row)| (top + i, row));
    if dw > sw || dh > sh {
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
    let xs: Vec<(usize, usize)> = (0..dw).map(|x| (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1))).collect();
    for (y, row) in rows {
        let (y0, y1) = (y * sh / dh, ((y + 1) * sh / dh).max(y * sh / dh + 1));
        for (x, &(x0, x1)) in xs.iter().enumerate() {
            let mut sum = [0u32; 3];
            for yy in y0..y1 {
                for p in src[(yy * sw + x0) * 4..(yy * sw + x1) * 4].chunks_exact(4) {
                    sum[0] += p[0] as u32;
                    sum[1] += p[1] as u32;
                    sum[2] += p[2] as u32;
                }
            }
            let n = ((y1 - y0) * (x1 - x0)) as u32;
            let o = x * 4;
            row[o] = (sum[0] / n) as u8;
            row[o + 1] = (sum[1] / n) as u8;
            row[o + 2] = (sum[2] / n) as u8;
            row[o + 3] = 255;
        }
    }
}

/// 明显变化的像素占比（任一通道差值超过阈值）。尺寸不同返回 -1。
pub fn change_ratio(a: &[u8], b: &[u8], threshold: u8) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let count = a.chunks_exact(4).zip(b.chunks_exact(4)).filter(|(p, q)| (0..3).any(|i| p[i].abs_diff(q[i]) > threshold)).count();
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
