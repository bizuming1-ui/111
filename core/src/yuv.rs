//! 屏幕像素 → H.264 编码器需要的 I420（BT.601 有限范围）。
use crate::image::resize;

/// 长边不超过 `long_side`，宽高取偶数。
pub fn fit(w: usize, h: usize, long_side: usize) -> (usize, usize) {
    let long = w.max(h).max(1);
    let scale = (long_side as f64 / long as f64).min(1.0);
    let even = |v: usize| (((v as f64 * scale).round() as usize) & !1).max(16);
    (even(w), even(h))
}

/// 返回连续的 Y、U、V 三个平面；`dw`、`dh` 必须是偶数。
pub fn bgra_to_i420(bgra: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    let scaled;
    let src: &[u8] = if (sw, sh) == (dw, dh) {
        bgra
    } else {
        scaled = resize(bgra, sw, sh, dw, dh);
        &scaled
    };
    let mut out = vec![0u8; dw * dh * 3 / 2];
    let (y_plane, chroma) = out.split_at_mut(dw * dh);
    let (u_plane, v_plane) = chroma.split_at_mut(dw * dh / 4);
    for (row, line) in src.chunks_exact(dw * 4).take(dh).enumerate() {
        for (col, p) in line.chunks_exact(4).enumerate() {
            let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
            y_plane[row * dw + col] = (((66 * r + 129 * g + 25 * b + 128) >> 8) + 16) as u8;
        }
    }
    for row in 0..dh / 2 {
        for col in 0..dw / 2 {
            let (mut b, mut g, mut r) = (0i32, 0i32, 0i32);
            for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let i = ((row * 2 + dy) * dw + col * 2 + dx) * 4;
                b += src[i] as i32;
                g += src[i + 1] as i32;
                r += src[i + 2] as i32;
            }
            let (b, g, r) = (b / 4, g / 4, r / 4);
            u_plane[row * dw / 2 + col] = (((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128) as u8;
            v_plane[row * dw / 2 + col] = (((112 * r - 94 * g - 18 * b + 128) >> 8) + 128) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_and_sizes() {
        assert_eq!(fit(2560, 1600, 960), (960, 600));
        assert_eq!(fit(1366, 768, 1920), (1366, 768));
        let white = bgra_to_i420(&[255; 16 * 16 * 4], 16, 16, 16, 16);
        assert_eq!((white[0], white[256], white[320]), (235, 128, 128));
        let red: Vec<u8> = [0, 0, 255, 255].repeat(16 * 16);
        let red = bgra_to_i420(&red, 16, 16, 16, 16);
        assert_eq!((red[0], red[256], red[320]), (82, 90, 240));
    }
}
