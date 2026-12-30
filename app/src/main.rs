// 发布版不弹控制台窗口；--console 子命令会附着到父终端输出。
#![recursion_limit = "256"]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod agent;
#[cfg_attr(not(windows), path = "linux/capture.rs")]
mod capture;
mod config;
mod gpu;
#[cfg_attr(not(windows), path = "linux/input_watch.rs")]
mod input_watch;
mod model;
mod net;
#[cfg_attr(not(windows), path = "linux/ocr.rs")]
mod ocr;
#[cfg_attr(not(windows), path = "linux/overlay.rs")]
mod overlay;
#[cfg_attr(not(windows), path = "linux/selftest.rs")]
mod selftest;
mod server;
mod tools;
#[cfg_attr(not(windows), path = "linux/uia.rs")]
mod uia;
mod vision;
#[cfg_attr(not(windows), path = "linux/win.rs")]
mod win;
#[cfg(windows)]
mod workbench;

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub(crate) fn data_dir() -> std::path::PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".local/share")));
    let d = base.unwrap_or_else(|| ".".into()).join("Nimbus");
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Linux：独立应用窗口用 Chromium 系浏览器；没有则打印地址
#[cfg(not(windows))]
pub(crate) fn find_browser() -> Option<std::path::PathBuf> {
    if win::is_wsl() {
        return None;
    }
    ["chromium", "chromium-browser", "google-chrome", "microsoft-edge", "brave-browser"].iter().find_map(|p| win::which(p))
}

#[cfg(windows)]
pub(crate) fn find_browser() -> Option<std::path::PathBuf> {
    let candidates = [
        ("ProgramFiles(x86)", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Microsoft\Edge\Application\msedge.exe"),
        ("ProgramFiles", r"Google\Chrome\Application\chrome.exe"),
        ("LOCALAPPDATA", r"Google\Chrome\Application\chrome.exe"),
        ("ProgramFiles(x86)", r"Google\Chrome\Application\chrome.exe"),
    ];
    candidates.iter().filter_map(|(var, rel)| Some(std::path::PathBuf::from(std::env::var_os(var)?).join(rel))).find(|p| p.exists())
}

pub(crate) fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    // RandomState 由系统安全随机数播种
    (0..3)
        .map(|i| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u64(now_ms() + i);
            format!("{:016X}", h.finish())
        })
        .collect()
}

#[cfg(windows)]
fn open_url(url: &str) -> Result<(), String> {
    win::shell_open(url, "")
}

/// WSL2 里用 Windows 默认浏览器打开控制面板（localhost 端口自动转发），面板不会挡住被操控的 Linux 桌面
#[cfg(not(windows))]
fn open_url(url: &str) -> Result<(), String> {
    println!("Nimbus: {url}");
    if win::is_wsl() {
        let _ = win::spawn_detached("cmd.exe", &["/c", "start", "", url]);
    }
    Ok(())
}

fn launch(args: &[String]) -> Result<(), String> {
    let value = |name: &str| args.iter().position(|a| a.eq_ignore_ascii_case(name)).and_then(|i| args.get(i + 1)).cloned();
    let has = |name: &str| args.iter().any(|a| a.eq_ignore_ascii_case(name));
    let mut change = serde_json::Map::new();
    if has("--unleashed") {
        // 全性能档；不改变确认策略
        change = serde_json::json!({ "speed": "turbo", "eager": true, "fastSettle": true, "smartWait": true, "batch": true, "frameWidth": 1280 }).as_object().unwrap().clone();
    }
    if !change.is_empty() {
        config::save(&serde_json::Value::Object(change))?;
    }
    capture::force_gdi(config::Config::load().string("capture", "auto") == "gdi");
    let port = value("--port").and_then(|p| p.parse().ok()).unwrap_or(0);
    let (listener, port) = server::bind(port)?;
    let token = std::env::var("NIMBUS_TOKEN").ok().filter(|t| t.len() >= 8).unwrap_or_else(token);
    let url = format!("http://localhost:{port}/#t={token}");
    let mut browser = None;
    if has("--no-window") {
        println!("Nimbus: {url}");
    } else if let Some(exe) = find_browser() {
        let profile = data_dir().join("browser");
        match std::process::Command::new(exe)
            .current_dir(data_dir())
            .args([format!("--app={url}"), format!("--user-data-dir={}", profile.display()), "--window-size=1240,840".into(), "--no-first-run".into(), "--no-default-browser-check".into(), "--disable-background-mode".into(), "--disable-background-timer-throttling".into(), "--disable-renderer-backgrounding".into()])
            .spawn()
        {
            Ok(child) => browser = Some(child),
            Err(_) => open_url(&url)?,
        }
    } else {
        open_url(&url)?;
    }
    if let Some(ready) = value("--ready-file") {
        let _ = std::fs::write(ready, "ok");
    }
    gpu::warm();
    // OCR 引擎后台预加载：第一步的安全审查不用等语言模型加载
    #[cfg(not(windows))]
    ocr::prewarm();
    // 启动即预热连接并选好线路（没有 Key 时不做任何事）
    model::preconnect(&config::Config::load());
    server::serve(listener, port, token, browser);
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    win::init();
    std::panic::set_hook(Box::new(|info| {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("launch.log")) {
            let _ = writeln!(f, "{} panic: {info}", win::local_time("iso"));
        }
    }));
    match args.first().map(String::as_str) {
        Some("version") => println!("nimbus {}", env!("CARGO_PKG_VERSION")),
        Some("selftest") => {
            let report = selftest::run(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(48));
            println!("{report}");
            // 窗口子系统下控制台不可见，同时写入文件
            let _ = std::fs::write(data_dir().join("selftest.txt"), &report);
        }
        Some("bench") => {
            let (ok, report) = match gpu::bench() {
                Ok(report) => (true, report),
                Err(e) => (false, format!("FAIL {e}")),
            };
            println!("{report}");
            let _ = std::fs::write(data_dir().join("bench.txt"), &report);
            std::process::exit(if ok { 0 } else { 1 });
        }
        // 把环境变量里的 百炼 Key 用 DPAPI 加密保存（安装脚本用；命令行里不出现 Key）
        Some("save-key") => {
            let key = std::env::var("DASHSCOPE_API_KEY").unwrap_or_default();
            let ok = !key.trim().is_empty() && config::save(&serde_json::json!({ "apiKey": key.trim() })).is_ok();
            std::process::exit(if ok { 0 } else { 1 });
        }
        Some("probe") => {
            let (ok, report) = match model::probe(&config::Config::load()) {
                Ok(report) => (true, report),
                Err(e) => (false, format!("FAIL {e}")),
            };
            println!("{report}");
            let _ = std::fs::write(data_dir().join("probe.txt"), &report);
            std::process::exit(if ok { 0 } else { 1 });
        }
        #[cfg(not(windows))]
        Some("workbench") => {
            eprintln!("workbench is part of the Windows build (./run.sh windows workbench)");
            std::process::exit(1);
        }
        #[cfg(windows)]
        Some("workbench") => {
            if let Err(e) = workbench::run(&args[1..]) {
                win::message_box(&format!("Nimbus Workbench failed: {e}"));
                std::process::exit(1);
            }
        }
        _ => {
            if let Err(e) = launch(&args) {
                let message = format!("Nimbus failed to start: {e}");
                let _ = std::fs::write(data_dir().join("launch.log"), &message);
                if let Some(i) = args.iter().position(|a| a == "--ready-file") && let Some(f) = args.get(i + 1) {
                    let _ = std::fs::write(f, format!("error: {e}"));
                }
                if args.iter().any(|a| a == "--no-window") { eprintln!("{message}") } else { win::message_box(&message) }
                std::process::exit(1);
            }
        }
    }
}
