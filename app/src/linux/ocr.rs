//! 本地 OCR（tesseract，可选）：不联网、不花 Token。没装时返回 `None`，调用方走原有流程。
use crate::win::{self, Frame};
use nimbus_core::geom::Rect;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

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
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    recognize_in(f, region, scale, (cores / 2).clamp(1, 6))
}

/// 横带之间上下各多带这么多原始像素，跨边界的文字行在其中一条里一定是完整的
const OVERLAP: usize = 64;
/// 每条横带至少这么高（原始像素）；更小的区域不值得切
const MIN_BAND: usize = 160;

fn recognize_in(f: &Frame, region: Rect, scale: i32, bands: usize) -> Option<Vec<Vec<(String, Rect)>>> {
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
    let n = bands.min(f.h as usize / MIN_BAND).max(1);
    // 每条横带：(喂给 tesseract 的行范围, 归它负责的行范围)，单位为放大后的像素
    let slices: Vec<(usize, usize, usize, usize)> = (0..n)
        .map(|i| {
            let (y0, y1) = (h * i / n, h * (i + 1) / n);
            (y0.saturating_sub(OVERLAP * k), (y1 + OVERLAP * k).min(h), y0, y1)
        })
        .collect();
    let results: Vec<Band> = std::thread::scope(|s| {
        let jobs: Vec<_> = [&dark, &light]
            .into_iter()
            .flat_map(|layer| slices.iter().map(move |&band| (layer, band)))
            .map(|(layer, (from, to, y0, y1))| (from, y0, y1, s.spawn(move || cached(&layer[from * w..to * w], w, to - from))))
            .collect();
        jobs.into_iter().map(|(from, y0, y1, job)| (from, y0, y1, job.join().ok().flatten())).collect()
    });
    if results.iter().all(|r| r.3.is_none()) {
        return None;
    }
    let k = k as i32;
    let mut out = Vec::new();
    for (from, y0, y1, lines) in results {
        for line in lines.iter().flat_map(|l| l.iter()) {
            // 重叠区里的行会被相邻两条都读到：只由中心所在的那条交出
            let top = line.iter().map(|w| w.1.y).min().unwrap_or(0);
            let bottom = line.iter().map(|w| w.1.bottom()).max().unwrap_or(0);
            let centre = from + (top + bottom).max(0) as usize / 2;
            if centre >= y0 && centre < y1 {
                out.push(line.iter().map(|(word, r)| (word.clone(), Rect::new(region.x + r.x / k, region.y + (r.y + from as i32) / k, r.w / k, r.h / k))).collect());
            }
        }
    }
    Some(out)
}

/// 一张图的识别结果：按行分组的 (词, 图内矩形)
type Lines = Vec<Vec<(String, Rect)>>;

/// (图像起始行, 负责区间起, 负责区间止, 结果)
type Band = (usize, usize, usize, Option<Arc<Lines>>);

/// (宽, 图像, 结果)
type Cache = Vec<(usize, Vec<u8>, Arc<Lines>)>;

/// 像素逐字节相同的横带直接复用上次结果（两层 × 最多 6 条，保留两轮）
fn cached(image: &[u8], w: usize, h: usize) -> Option<Arc<Lines>> {
    static CACHE: Mutex<Cache> = Mutex::new(Vec::new());
    {
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(i) = cache.iter().position(|c| c.0 == w && c.1 == image) {
            let hit = cache.remove(i);
            let lines = hit.2.clone();
            cache.push(hit);
            return Some(lines);
        }
    }
    let lines = Arc::new(tesseract(image, w, h)?);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    cache.push((w, image.to_vec(), lines.clone()));
    if cache.len() > 24 {
        cache.remove(0);
    }
    Some(lines)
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

fn tesseract(image: &[u8], w: usize, h: usize) -> Option<Lines> {
    let mut pnm = format!("P5\n{w} {h}\n255\n").into_bytes();
    pnm.extend_from_slice(image);
    let languages = languages();
    let mut child = Command::new("tesseract").args(["stdin", "stdout", "-l", languages, "--psm", "11", "tsv"]).env("OMP_THREAD_LIMIT", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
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
        let rect = Rect::new(n(6), n(7), n(8), n(9));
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

/// `DISPLAY=:99 cargo test --release -p nimbus -- --ignored --test-threads=1`（需要 xterm 与 tesseract）
#[cfg(test)]
mod desktop_tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    #[ignore]
    fn banded_ocr_finds_every_button_word_the_single_pass_finds() {
        let script = "for i in $(seq 56); do echo \"Row $i  File Edit Delete Send Submit Save Open Cancel Settings  删除 发送 支付 $i\"; done; sleep 120";
        let mut term = Command::new("xterm").args(["-u8", "-maximized", "-fa", "DejaVu Sans Mono", "-fs", "12", "-e", "bash", "-c", script]).env("LC_ALL", "C.UTF-8").stderr(Stdio::null()).spawn().expect("xterm");
        std::thread::sleep(Duration::from_millis(2500));
        let screen = win::screen();
        let frame = win::capture(screen).unwrap();
        let count = |lines: &Lines, word: &str| lines.iter().flatten().filter(|w| w.0.contains(word)).count();
        let t = Instant::now();
        let single = recognize_in(&frame, screen, 2, 1).unwrap();
        let one = t.elapsed();
        let t = Instant::now();
        let banded = recognize_in(&frame, screen, 2, 4).unwrap();
        let four = t.elapsed();
        let t = Instant::now();
        let again = recognize_in(&frame, screen, 2, 4).unwrap();
        let hit = t.elapsed();
        let _ = term.kill();
        println!("OCR {}x{}: single {one:?}, 4 bands {four:?}, unchanged screen {hit:?}", screen.w, screen.h);
        assert_eq!(banded, again);
        for word in ["Delete", "Send", "Submit", "Cancel"] {
            let (a, b) = (count(&single, word), count(&banded, word));
            println!("  {word}: single {a}, banded {b}");
            assert!(a > 20 && b >= a * 98 / 100 && b <= 56, "{word}: {a} vs {b}");
        }
    }
}
