//! 图像处理（BGRA）。
/// 面积平均缩放：缩小时比双三次更能保住细文字的笔画。
pub fn resize(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if sw == dw && sh == dh {
        return src.to_vec();
    }
    let mut out = vec![0u8; dw * dh * 4];
    if dw > sw || dh > sh {
        // 放大：双线性
        for y in 0..dh {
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
                    out[(y * dw + x) * 4 + c] = v.round() as u8;
                }
            }
        }
        return out;
    }
    let xs: Vec<(usize, usize)> = (0..dw).map(|x| (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1))).collect();
    for y in 0..dh {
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
            let o = (y * dw + x) * 4;
            out[o] = (sum[0] / n) as u8;
            out[o + 1] = (sum[1] / n) as u8;
            out[o + 2] = (sum[2] / n) as u8;
            out[o + 3] = 255;
        }
    }
    out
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
