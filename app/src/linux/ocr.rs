//! 本地 OCR（tesseract，可选）：不联网、不花 Token。没装时返回 `None`，调用方走原有流程。
use crate::win::{self, Frame};
use nimbus_core::geom::Rect;
use std::io::Write;
use std::process::{Command, Stdio};

/// 识别屏幕区域内的文字，返回按行分组的 (词, 屏幕矩形)。
pub fn read(region: Rect) -> Option<Vec<Vec<(String, Rect)>>> {
    let raw = win::capture(region).ok()?;
    recognize(&raw, region, 2)
}

pub fn available() -> bool {
    static FOUND: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| win::which("tesseract").is_some());
    *FOUND
}

pub fn recognize(f: &Frame, region: Rect, scale: i32) -> Option<Vec<Vec<(String, Rect)>>> {
    if !available() {
        return None;
    }
    let (w, h) = (f.w as usize, f.h as usize);
    let gray: Vec<u8> = f.bgra.chunks_exact(4).map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
    let k = scale.clamp(1, 3) as usize;
    let big = upscale(&gray, w, h, k);
    let (w, h) = (w * k, h * k);
    // 深色笔画与浅色笔画分两层并行识别：浅底深字、彩色按钮上的白字都能读出
    // （tesseract 整幅阈值会把红色按钮连字一起涂黑，而“删除”类按钮恰好最常见这种样式）
    let (dark, light) = layers(&big, w, h);
    let k = k as i32;
    let (a, b) = std::thread::scope(|s| {
        let dark = s.spawn(|| tesseract(&dark, w, h, region, k));
        let light = tesseract(&light, w, h, region, k);
        (dark.join().ok().flatten(), light)
    });
    match (a, b) {
        (None, None) => None,
        (a, b) => Some(a.into_iter().chain(b).flatten().collect()),
    }
}

/// 双线性放大
fn upscale(src: &[u8], w: usize, h: usize, k: usize) -> Vec<u8> {
    if k == 1 {
        return src.to_vec();
    }
    let (bw, bh) = (w * k, h * k);
    let mut out = vec![0u8; bw * bh];
    for y in 0..bh {
        let fy = ((y * 256 + 128) / k).saturating_sub(128);
        let (y0, ty) = (fy / 256, fy % 256);
        let y1 = (y0 + 1).min(h - 1);
        for x in 0..bw {
            let fx = ((x * 256 + 128) / k).saturating_sub(128);
            let (x0, tx) = (fx / 256, fx % 256);
            let x1 = (x0 + 1).min(w - 1);
            let top = src[y0 * w + x0] as usize * (256 - tx) + src[y0 * w + x1] as usize * tx;
            let bottom = src[y1 * w + x0] as usize * (256 - tx) + src[y1 * w + x1] as usize * tx;
            out[y * bw + x] = ((top * (256 - ty) + bottom * ty) >> 16) as u8;
        }
    }
    out
}

/// 局部对比度二值化 → (比周围暗的笔画, 比周围亮的笔画)，都输出为白底黑字
fn layers(gray: &[u8], w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    const R: usize = 17;
    const CONTRAST: u32 = 36;
    // 积分图：任意窗口均值 O(1)
    let mut sum = vec![0u64; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0u64;
        for x in 0..w {
            row += gray[y * w + x] as u64;
            sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
        }
    }
    let (mut dark, mut light) = (vec![255u8; w * h], vec![255u8; w * h]);
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(R), (y + R + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(R), (x + R + 1).min(w));
            let total = sum[y1 * (w + 1) + x1] + sum[y0 * (w + 1) + x0] - sum[y0 * (w + 1) + x1] - sum[y1 * (w + 1) + x0];
            let mean = (total / ((x1 - x0) * (y1 - y0)) as u64) as u32;
            let v = gray[y * w + x] as u32;
            if v + CONTRAST < mean {
                dark[y * w + x] = 0;
            } else if v > mean + CONTRAST {
                light[y * w + x] = 0;
            }
        }
    }
    (dark, light)
}

fn tesseract(image: &[u8], w: usize, h: usize, region: Rect, scale: i32) -> Option<Vec<Vec<(String, Rect)>>> {
    let mut pnm = format!("P5\n{w} {h}\n255\n").into_bytes();
    pnm.extend_from_slice(image);
    let languages = languages();
    let mut child = Command::new("tesseract").args(["stdin", "stdout", "-l", languages, "--psm", "11", "tsv"]).env("OMP_THREAD_LIMIT", "2").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(&pnm).ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    let mut lines: Vec<((u32, u32, u32), Vec<(String, Rect)>)> = Vec::new();
    for row in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
        let c: Vec<&str> = row.split('\t').collect();
        if c.len() < 12 || c[0] != "5" || c[11].trim().is_empty() {
            continue;
        }
        let n = |i: usize| c[i].parse::<i32>().unwrap_or(0);
        let key = (n(2) as u32, n(3) as u32, n(4) as u32);
        let rect = Rect::new(region.x + n(6) / scale, region.y + n(7) / scale, n(8) / scale, n(9) / scale);
        match lines.last_mut().filter(|l| l.0 == key) {
            Some(l) => l.1.push((c[11].to_string(), rect)),
            None => lines.push((key, vec![(c[11].to_string(), rect)])),
        }
    }
    Some(lines.into_iter().map(|l| l.1).collect())
}


/// 装了中文语言包就一起识别（不同发行版的数据目录不同，直接问 tesseract）
fn languages() -> &'static str {
    static FOUND: std::sync::LazyLock<&str> = std::sync::LazyLock::new(|| {
        let list = Command::new("tesseract").arg("--list-langs").output().map(|o| [o.stdout, o.stderr].concat()).unwrap_or_default();
        if String::from_utf8_lossy(&list).lines().any(|l| l.trim() == "chi_sim") { "eng+chi_sim" } else { "eng" }
    });
    &FOUND
}
