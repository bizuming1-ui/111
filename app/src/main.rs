// 发布版不弹控制台窗口；--console 子命令会附着到父终端输出。
#![recursion_limit = "256"]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("Nimbus runs on Windows 10/11 only");
}

#[cfg(windows)]
mod agent;
#[cfg(windows)]
mod capture;
#[cfg(windows)]
mod config;
#[cfg(windows)]
mod input_watch;
#[cfg(windows)]
mod model;
#[cfg(windows)]
mod net;
#[cfg(windows)]
mod ocr;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod selftest;
#[cfg(windows)]
mod server;
#[cfg(windows)]
mod tools;
#[cfg(windows)]
mod uia;
#[cfg(windows)]
mod vision;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod workbench;

#[cfg(windows)]
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

#[cfg(windows)]
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

#[cfg(windows)]
pub(crate) fn data_dir() -> std::path::PathBuf {
    let d = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("Nimbus");
    let _ = std::fs::create_dir_all(&d);
    d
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

#[cfg(windows)]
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
            Err(_) => win::shell_open(&url, "")?,
        }
    } else {
        win::shell_open(&url, "")?;
    }
    if let Some(ready) = value("--ready-file") {
        let _ = std::fs::write(ready, "ok");
    }
    // 启动即预热连接并选好线路（没有 Key 时不做任何事）
    model::preconnect(&config::Config::load());
    server::serve(listener, port, token, browser);
    Ok(())
}

#[cfg(windows)]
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
        // 把环境变量里的 DeepSeek Key 用 DPAPI 加密保存（安装脚本用；命令行里不出现 Key）
        Some("save-key") => {
            let key = std::env::var("DEEPSEEK_API_KEY").unwrap_or_default();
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
