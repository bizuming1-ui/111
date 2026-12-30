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
    recognize_in(f, region, scale, default_bands())
}

fn default_bands() -> usize {
    (std::thread::available_parallelism().map_or(2, |n| n.get()) / 2).clamp(1, 6)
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

// 预处理与常驻引擎在 C++（app/native/ocr.cpp）
unsafe extern "C" {
    fn nb_ocr_upscale(src: *const u8, w: usize, h: usize, k: usize, top: usize, rows: usize, out: *mut u8);
    fn nb_ocr_layers(gray: *const u8, w: usize, h: usize, top: usize, rows: usize, dark: *mut u8, light: *mut u8) -> std::ffi::c_int;
}

/// 预处理分几条线程（行与行互不依赖，任意切分结果相同）
fn rows_per_thread(h: usize) -> usize {
    h.div_ceil(std::thread::available_parallelism().map_or(2, |n| n.get()).min(8)).max(1)
}

/// 双线性放大
fn upscale(src: &[u8], w: usize, h: usize, k: usize) -> Vec<u8> {
    assert!(src.len() >= w * h);
    if k == 1 {
        return src.to_vec();
    }
    let (bw, bh) = (w * k, h * k);
    let mut out = vec![0u8; bw * bh];
    if out.is_empty() {
        return out;
    }
    let rows = rows_per_thread(bh);
    std::thread::scope(|s| {
        for (i, band) in out.chunks_mut(rows * bw).enumerate() {
            // SAFETY: src 长度已核对；band 恰好是从第 i*rows 行起的整数行
            s.spawn(move || unsafe { nb_ocr_upscale(src.as_ptr(), w, h, k, i * rows, band.len() / bw, band.as_mut_ptr()) });
        }
    });
    out
}

/// 局部对比度二值化 → (比周围暗的笔画, 比周围亮的笔画)，都输出为白底黑字
fn layers(gray: &[u8], w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    assert!(gray.len() >= w * h);
    let (mut dark, mut light) = (vec![255u8; w * h], vec![255u8; w * h]);
    if dark.is_empty() {
        return (dark, light);
    }
    let rows = rows_per_thread(h);
    std::thread::scope(|s| {
        for (i, (d, l)) in dark.chunks_mut(rows * w).zip(light.chunks_mut(rows * w)).enumerate() {
            // SAFETY: gray 长度已核对；d 与 l 恰好是从第 i*rows 行起的整数行
            s.spawn(move || unsafe { nb_ocr_layers(gray.as_ptr(), w, h, i * rows, d.len() / w, d.as_mut_ptr(), l.as_mut_ptr()) });
        }
    });
    (dark, light)
}

/// 进程内常驻引擎池：语言模型只加载一次。`NIMBUS_OCR=cli` 强制走旧的命令行方式。
#[cfg(libtess)]
mod engine {
    use std::ffi::{CString, c_char, c_void};
    use std::sync::Mutex;

    unsafe extern "C" {
        fn nb_ocr_new(languages: *const c_char) -> *mut c_void;
        fn nb_ocr_run(handle: *mut c_void, pnm: *const u8, len: usize) -> *mut c_char;
        fn nb_ocr_free_text(text: *mut c_char);
    }

    struct Engine(*mut c_void);
    // SAFETY: 引擎从池里取出后只被一个线程使用，用完才放回
    unsafe impl Send for Engine {}

    static POOL: Mutex<Vec<Engine>> = Mutex::new(Vec::new());

    fn create() -> Option<Engine> {
        if std::env::var("NIMBUS_OCR").is_ok_and(|v| v == "cli") {
            return None;
        }
        let languages = CString::new(super::languages()).ok()?;
        // SAFETY: 以 NUL 结尾的语言名，调用期间有效
        let handle = unsafe { nb_ocr_new(languages.as_ptr()) };
        (!handle.is_null()).then_some(Engine(handle))
    }

    fn pool() -> std::sync::MutexGuard<'static, Vec<Engine>> {
        POOL.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// 启动时在后台备好引擎，第一步不用现加载
    pub fn warm(count: usize) {
        while pool().len() < count {
            let Some(e) = create() else { return };
            pool().push(e);
        }
    }

    /// TSV（无表头）；引擎不可用时返回 `None`
    pub fn tsv(pnm: &[u8]) -> Option<String> {
        let idle = pool().pop();
        let engine = idle.or_else(create)?;
        // SAFETY: 句柄有效且当前线程独占；返回的字符串拷贝后立即释放
        let text = unsafe {
            let raw = nb_ocr_run(engine.0, pnm.as_ptr(), pnm.len());
            (!raw.is_null()).then(|| {
                let text = std::ffi::CStr::from_ptr(raw).to_string_lossy().into_owned();
                nb_ocr_free_text(raw);
                text
            })
        };
        pool().push(engine);
        text
    }
}

/// 后台预加载引擎（数量 = 一次整屏识别会同时用到的个数）。
pub fn prewarm() {
    #[cfg(libtess)]
    std::thread::spawn(|| {
        if available() {
            engine::warm(default_bands() * 2);
        }
    });
}

fn tesseract(image: &[u8], w: usize, h: usize) -> Option<Lines> {
    let mut pnm = format!("P5\n{w} {h}\n255\n").into_bytes();
    pnm.extend_from_slice(image);
    #[cfg(libtess)]
    if let Some(tsv) = engine::tsv(&pnm) {
        return Some(parse(&tsv, 0));
    }
    command_line(&pnm)
}

/// 旧路径（进程内引擎不可用时的退路）
fn command_line(pnm: &[u8]) -> Option<Lines> {
    let languages = languages();
    let mut child = Command::new("tesseract").args(["stdin", "stdout", "-l", languages, "--psm", "11", "tsv"]).env("OMP_THREAD_LIMIT", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    child.stdin.take()?.write_all(pnm).ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse(&String::from_utf8_lossy(&out.stdout), 1))
}

/// TSV → 按行分组的词。命令行输出带一行表头，库接口不带。
fn parse(tsv: &str, header: usize) -> Lines {
    let mut lines: Vec<((u32, u32, u32), Vec<(String, Rect)>)> = Vec::new();
    for row in tsv.lines().skip(header) {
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
    lines.into_iter().map(|l| l.1).collect()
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

    /// 预处理：C++ 多线程结果必须与原始定义逐字节一致（不需要桌面）
    #[test]
    fn native_preprocessing_matches_the_definition() {
        let (w, h) = (317usize, 203usize);
        let src: Vec<u8> = (0..w * h).map(|i| ((i * 31 / 7) ^ (i / 97)) as u8).collect();
        for k in 1..=3 {
            let (bw, bh) = (w * k, h * k);
            let big = upscale(&src, w, h, k);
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
                    let want = if k == 1 { src[y * w + x] } else { ((top * (256 - ty) + bottom * ty) >> 16) as u8 };
                    assert_eq!(big[y * bw + x], want, "upscale k={k} at {x},{y}");
                }
            }
        }
        let (dark, light) = layers(&src, w, h);
        for y in 0..h {
            for x in 0..w {
                let (x0, x1, y0, y1) = (x.saturating_sub(17), (x + 18).min(w), y.saturating_sub(17), (y + 18).min(h));
                let total: u64 = (y0..y1).map(|yy| src[yy * w + x0..yy * w + x1].iter().map(|&v| v as u64).sum::<u64>()).sum();
                let mean = (total / ((x1 - x0) * (y1 - y0)) as u64) as u32;
                let v = src[y * w + x] as u32;
                assert_eq!(dark[y * w + x] == 0, v + 36 < mean, "dark at {x},{y}");
                assert_eq!(light[y * w + x] == 0, v > mean + 36, "light at {x},{y}");
            }
        }
    }

    /// 常驻引擎与命令行 tesseract 在真实屏幕画面上必须给出完全相同的词和框
    #[cfg(libtess)]
    #[test]
    #[ignore]
    fn resident_engine_reads_exactly_what_the_command_line_reads() {
        let script = "for i in $(seq 40); do echo \"Row $i  File Edit Delete Send Submit Save Open Cancel Settings  删除 发送 支付 $i\"; done; sleep 120";
        let mut term = Command::new("xterm").args(["-u8", "-maximized", "-fa", "DejaVu Sans Mono", "-fs", "12", "-e", "bash", "-c", script]).env("LC_ALL", "C.UTF-8").stderr(Stdio::null()).spawn().expect("xterm");
        std::thread::sleep(Duration::from_millis(2500));
        let screen = win::screen();
        let frame = win::capture(screen).unwrap();
        let _ = term.kill();
        let (w, h) = (frame.w as usize, frame.h as usize);
        let gray: Vec<u8> = frame.bgra.chunks_exact(4).map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
        let t = Instant::now();
        let (dark, light) = layers(&upscale(&gray, w, h, 2), w * 2, h * 2);
        println!("preprocess {w}x{h} x2: {:?}", t.elapsed());
        engine::warm(1);
        for (name, layer) in [("dark", dark), ("light", light)] {
            // 整层与一条横带各比一次
            for rows in [h * 2, h / 2] {
                let mut pnm = format!("P5\n{} {rows}\n255\n", w * 2).into_bytes();
                pnm.extend_from_slice(&layer[..w * 2 * rows]);
                let t = Instant::now();
                let cli = command_line(&pnm).unwrap();
                let slow = t.elapsed();
                let t = Instant::now();
                let resident = parse(&engine::tsv(&pnm).unwrap(), 0);
                let fast = t.elapsed();
                println!("{name} {rows} rows: command line {slow:?}, resident {fast:?}, {} lines", cli.len());
                assert_eq!(cli, resident, "{name} {rows}");
                assert_eq!(resident, parse(&engine::tsv(&pnm).unwrap(), 0), "repeatable");
            }
        }
    }

    /// 整屏识别流水线耗时（含预处理与横带并行）。`NIMBUS_OCR=cli` 跑旧的进程方式做对照。
    #[test]
    #[ignore = "timing"]
    fn bench_full_screen_recognition() {
        for (label, rows) in [("sparse window", 4), ("dense text", 40)] {
            let script = format!("for i in $(seq {rows}); do echo \"Row $i  File Edit Delete Send Save Open Cancel 删除 发送 $i\"; done; sleep 120");
            let mut term = Command::new("xterm").args(["-u8", "-maximized", "-fa", "DejaVu Sans Mono", "-fs", "12", "-e", "bash", "-c", &script]).env("LC_ALL", "C.UTF-8").stderr(Stdio::null()).spawn().expect("xterm");
            std::thread::sleep(Duration::from_millis(2500));
            let screen = win::screen();
            let mut frame = win::capture(screen).unwrap();
            let _ = term.kill();
            prewarm();
            std::thread::sleep(Duration::from_millis(3000));
            let mut times = Vec::new();
            for i in 0..5u8 {
                // 每轮改动每条横带里的几个像素，避开“画面没变直接复用”的缓存
                let pixels = Arc::make_mut(&mut frame.bgra);
                for y in (20..frame.h as usize).step_by(100) {
                    pixels[(y * frame.w as usize + frame.w as usize - 8) * 4..][..12].fill(i * 50 + 5);
                }
                let t = Instant::now();
                recognize(&frame, screen, 2).unwrap();
                times.push(t.elapsed());
            }
            times.sort();
            println!("BENCH {label}: median {:?}, best {:?}", times[2], times[0]);
        }
    }
}
