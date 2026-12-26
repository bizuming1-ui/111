//! 端到端自检（原 tools/e2e.py 的 Rust 版）：启动真实的 nimbus.exe，模型接口由本测试模拟（SSE）。
//! 会操作桌面，需显式运行：cargo test --release -p nimbus --test e2e -- --ignored --nocapture
#![cfg(windows)]
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOKEN: &str = "e2etoken123456";

#[derive(Default)]
struct Seen {
    main: Vec<Value>,
    subs: Vec<Value>,
    window: Option<std::process::Child>,
}

fn script(turn: usize) -> Vec<(&'static str, Value)> {
    match turn {
        0 => vec![("open_app", json!({ "target": "notepad" }))],
        1 => vec![("act", json!({ "steps": [
            { "do": "type_text", "text": "Nimbus 2 端到端 OK" },
            { "do": "click", "x": 500, "y": 500, "target": "text area" }
        ] }))],
        2 => vec![("delegate", json!({ "tasks": ["write A", "write B", "write C"] }))],
        3 => vec![("run_powershell", json!({ "command": "Remove-Item C:\\nothing" }))],
        _ => vec![("task_done", json!({ "summary": "E2E finished", "success": true }))],
    }
}

fn read_http(s: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut data = Vec::new();
    let mut byte = [0u8; 1];
    while !data.ends_with(b"\r\n\r\n") {
        s.read_exact(&mut byte).ok()?;
        data.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&data).into_owned();
    let length = head.lines().filter_map(|l| l.split_once(':')).find(|h| h.0.eq_ignore_ascii_case("content-length")).and_then(|h| h.1.trim().parse().ok()).unwrap_or(0);
    let mut body = vec![0u8; length];
    s.read_exact(&mut body).ok()?;
    let first = head.lines().next()?.to_string();
    Some((first, head, body))
}

fn mock() -> (u16, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Seen>> = Default::default();
    let shared = seen.clone();
    std::thread::spawn(move || {
        for mut s in listener.incoming().flatten() {
            let shared = shared.clone();
            std::thread::spawn(move || {
                let Some((first, _, body)) = read_http(&mut s) else { return };
                if first.starts_with("GET") {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
                    return;
                }
                let body: Value = serde_json::from_slice(&body).unwrap_or_default();
                let (calls, text) = {
                    let mut seen = shared.lock().unwrap();
                    if body.get("tools").is_none() {
                        let sub = body["messages"][0].to_string().contains("sub-agent");
                        if sub {
                            seen.subs.push(body.clone());
                        }
                        (vec![], if sub { "sub result" } else { r#"{"found":false}"# })
                    } else {
                        let turn = seen.main.len();
                        seen.main.push(body.clone());
                        (script(turn), "")
                    }
                };
                if calls.first().is_some_and(|c| c.0 == "act") {
                    // 让屏幕确实发生变化（另起线程，不拖慢应答），下一步应带上视频片段
                    let shared = shared.clone();
                    std::thread::spawn(move || {
                        let child = std::process::Command::new("winver.exe").spawn().ok();
                        shared.lock().unwrap().window = child;
                    });
                    std::thread::sleep(Duration::from_millis(1500));
                }
                let mut out = String::from("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n");
                let mut send = |v: Value| out += &format!("data: {v}\n\n");
                send(json!({ "choices": [{ "delta": { "reasoning_content": "thinking" } }] }));
                if !text.is_empty() {
                    send(json!({ "choices": [{ "delta": { "content": text } }] }));
                }
                for (i, (name, args)) in calls.iter().enumerate() {
                    // 参数分两段发送，覆盖流式拼接与 act 的逐步释放
                    let a = args.to_string();
                    let mut cut = a.len() / 2;
                    while !a.is_char_boundary(cut) {
                        cut += 1;
                    }
                    send(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": i, "id": format!("c{i}_{name}"), "function": { "name": name, "arguments": &a[..cut] } }] } }] }));
                    send(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": i, "function": { "arguments": &a[cut..] } }] } }] }));
                }
                send(json!({ "choices": [{ "delta": {}, "finish_reason": if calls.is_empty() { "stop" } else { "tool_calls" } }], "usage": { "total_tokens": 100, "prompt_tokens": 80, "completion_tokens": 20 } }));
                out += "data: [DONE]\n\n";
                let _ = s.write_all(out.as_bytes());
                // 子进程可能继承了套接字句柄，显式发送 FIN
                let _ = s.shutdown(std::net::Shutdown::Write);
            });
        }
    });
    (port, seen)
}

struct App {
    port: u16,
    child: std::process::Child,
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

impl App {
    fn raw(&self, path: &str, body: Option<Value>, token: &str, host: Option<&str>) -> Option<(u16, Vec<u8>)> {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).ok()?;
        s.set_read_timeout(Some(Duration::from_secs(20))).ok()?;
        let body = body.map(|b| b.to_string()).unwrap_or_default();
        let method = if body.is_empty() { "GET" } else { "POST" };
        let host = host.map_or(format!("127.0.0.1:{}", self.port), String::from);
        write!(s, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nX-Nimbus-Token: {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).ok()?;
        let mut all = Vec::new();
        s.read_to_end(&mut all).ok()?;
        let split = all.windows(4).position(|w| w == b"\r\n\r\n")?;
        let status = String::from_utf8_lossy(&all[..split]).split(' ').nth(1)?.parse().ok()?;
        Some((status, all[split + 4..].to_vec()))
    }

    fn api(&self, path: &str, body: Option<Value>) -> Value {
        let (_, raw) = self.raw(path, body, TOKEN, None).expect("api");
        serde_json::from_slice(&raw).unwrap_or_default()
    }

    /// 发任务并收集事件；确认与提问一律拒绝。
    fn task(&self, task: &str) -> Vec<Value> {
        self.api("/api/reset", Some(json!({})));
        self.api("/api/task", Some(json!({ "task": task })));
        let (mut events, mut since, clock) = (Vec::new(), 0, Instant::now());
        while clock.elapsed() < Duration::from_secs(90) {
            let d = self.api(&format!("/api/events?since={since}"), None);
            for e in d["events"].as_array().into_iter().flatten() {
                since = e["seq"].as_u64().unwrap_or(since);
                if e["type"] == "confirm" || e["type"] == "question" {
                    self.api("/api/reply", Some(json!({ "id": e["id"], "approved": false, "text": "no" })));
                }
                events.push(e.clone());
            }
            if d["running"] == false && events.iter().any(|e| e["type"] == "done" || e["type"] == "error") {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        events
    }
}

#[test]
#[ignore = "operates the desktop"]
fn end_to_end() {
    let (mock_port, seen) = mock();
    let home = std::env::temp_dir().join(format!("nimbus-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("config.json"), json!({ "provider": "bailian", "profile": 2, "baseUrl": format!("http://127.0.0.1:{mock_port}/v1"), "hud": "keep", "race": 1, "perception": false, "effort": "low", "userPause": false }).to_string()).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_nimbus"))
        .args(["--no-window", "--port", &port.to_string()])
        .env("NIMBUS_HOME", &home)
        .env("NIMBUS_TOKEN", TOKEN)
        .env("DASHSCOPE_API_KEY", "sk-e2e-not-a-real-key")
        .spawn()
        .expect("start nimbus");
    let mut app = App { port, child };
    let mut failures = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| {
        println!("{} {name}{}", if ok { "PASS" } else { "FAIL" }, if ok { String::new() } else { format!("  {detail}") });
        if !ok {
            failures.push(name.to_string());
        }
    };
    for _ in 0..150 {
        if app.raw("/api/config", None, TOKEN, None).is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let page = app.raw("/", None, TOKEN, None).unwrap();
    check("embedded UI", page.0 == 200 && String::from_utf8_lossy(&page.1).contains("app.js"), String::new());
    check("bad token refused", app.raw("/api/config", None, "x", None).unwrap().0 == 401, String::new());
    check("Host header checked", app.raw("/api/config", None, TOKEN, Some("evil.example")).unwrap().0 == 403, String::new());
    let cfg = app.api("/api/config", None);
    check("config hides key", cfg["hasKey"] == true && !cfg.to_string().contains("sk-e2e"), cfg.to_string());
    app.api("/api/config", Some(json!({ "speed": "fast", "maxSteps": 30, "apiKey": "sk-saved-abcdefgh123" })));
    let cfg = app.api("/api/config", None);
    let stored = std::fs::read_to_string(home.join("config.json")).unwrap_or_default();
    check("config saved with DPAPI", cfg["maxSteps"] == 30 && cfg["keySource"] == "saved" && !stored.contains("sk-saved"), cfg.to_string());
    let lib = app.api("/api/library", None);
    let name = lib["skillCatalog"][0]["name"].as_str().unwrap_or("").to_string();
    check("skills and agents", lib["skills"].as_array().is_some_and(|a| a.len() >= 4) && lib["agents"].as_array().is_some_and(|a| a.len() >= 3) && !name.is_empty(), lib.to_string());
    let has = |app: &App| app.api("/api/library", None)["skills"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == name.as_str()));
    app.api("/api/library/install", Some(json!({ "kind": "skill", "catalog": name })));
    check("install skill", has(&app), String::new());
    app.api("/api/library/remove", Some(json!({ "kind": "skill", "name": name })));
    check("remove skill", !has(&app), String::new());

    let ev = app.task("打开记事本");
    let done = ev.iter().find(|e| e["type"] == "done");
    check("instant command without model", done.is_some_and(|d| d["tokens"] == 0) && seen.lock().unwrap().main.is_empty(), format!("{ev:?}"));

    let ev = app.task("write a line in notepad and finish");
    let results: Vec<&Value> = ev.iter().filter(|e| e["type"] == "tool_result").collect();
    let labels: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool").filter_map(|e| e["label"].as_str()).collect();
    check("model flow finishes", ev.iter().any(|e| e["type"] == "done" && e["success"] == true && e["summary"] == "E2E finished"), format!("{ev:?}"));
    check("open, type, click succeed", results.iter().filter(|r| r["ok"] == true).count() >= 3, format!("{results:?}"));
    check("act batch expands into steps", labels.iter().any(|l| l.starts_with("Type")) && labels.iter().any(|l| l.starts_with("Click")), format!("{labels:?}"));
    let s = seen.lock().unwrap();
    check("3 sub-agents without tools", s.subs.len() == 3 && s.subs.iter().all(|b| b.get("tools").is_none()), s.subs.len().to_string());
    check("dangerous command confirmed and denied", ev.iter().any(|e| e["type"] == "confirm") && results.iter().any(|r| r["output"].as_str().is_some_and(|o| o.contains("denied"))), format!("{results:?}"));
    check("events", ["thinking", "usage", "timing", "screenshot", "observation"].iter().all(|t| ev.iter().any(|e| e["type"] == *t)), String::new());
    let parts = |b: &Value, kind: &str| b["messages"].as_array().into_iter().flatten().flat_map(|m| m["content"].as_array().into_iter().flatten()).filter(|p| p["type"] == kind).count();
    let tools = |b: &Value| b["tools"].as_array().map(|t| t.iter().filter_map(|f| f["function"]["name"].as_str().map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
    check("request shape", s.main.first().is_some_and(|b| b["parallel_tool_calls"] == true && b["model"] == "qwen3.8-flash" && tools(b).contains(&"act".to_string()) && parts(b, "image_url") >= 1), String::new());
    let images: Vec<usize> = s.main.iter().map(|b| parts(b, "image_url")).collect();
    check("only newest screenshot kept", images.iter().all(|&n| (1..=4).contains(&n)), format!("{images:?}"));
    let videos: Vec<usize> = s.main.iter().map(|b| parts(b, "video")).collect();
    check("desktop video clip sent after screen changes", videos.iter().any(|&n| n == 1) && videos.iter().all(|&n| n <= 1), format!("{videos:?}"));
    let clip_ok = s.main.iter().flat_map(|b| b["messages"].as_array().cloned().unwrap_or_default()).flat_map(|m| m["content"].as_array().cloned().unwrap_or_default()).filter(|p| p["type"] == "video").all(|p| p["video"].as_array().is_some_and(|v| v.len() >= 4) && p["fps"].as_f64().is_some_and(|f| (0.1..=10.0).contains(&f)));
    check("clip has >=4 frames and valid fps", clip_ok, String::new());
    drop(s);
    if let Some(mut w) = seen.lock().unwrap().window.take() {
        let _ = w.kill();
    }
    let log = app.api("/api/log", None);
    check("execution log, keys masked", log["summary"]["steps"].as_u64().is_some_and(|n| n >= 3) && !log.to_string().contains("sk-saved"), log["summary"].to_string());
    check("history", app.api("/api/history", None)["items"].as_array().is_some_and(|a| a.len() >= 2), String::new());
    let d = app.api("/api/delete", Some(json!({})));
    check("delete conversation", d["ok"] == true && app.api("/api/events?since=0", None)["events"].as_array().is_some_and(Vec::is_empty), d.to_string());
    app.api("/api/window", Some(json!({ "action": "close" })));
    let clock = Instant::now();
    let mut status = None;
    while status.is_none() && clock.elapsed() < Duration::from_secs(15) {
        status = app.child.try_wait().ok().flatten();
        std::thread::sleep(Duration::from_millis(100));
    }
    check("close request exits", status.is_some_and(|s| s.success()), format!("{status:?}"));
    let _ = std::fs::remove_dir_all(&home);
    assert!(failures.is_empty(), "E2E failed: {failures:?}");
}
