//! 端到端自检：启动真实的 nimbus.exe，Qwen3.8-Flash 由本测试按 OpenAI SSE 协议模拟（HTTP）。
//! 它验证程序本身（协议、推流、解析、执行、确认），不验证模型智力。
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
    requests: Vec<Value>,
    turns: usize,
}

fn reply(turn: usize) -> Vec<(&'static str, Value)> {
    match turn {
        0 => vec![("open_app", json!({ "target": "notepad" }))],
        1 => vec![("wait", json!({ "ms": 600 })), ("type_text", json!({ "text": "Nimbus 3 端到端 OK" })), ("click", json!({ "x": 500, "y": 500, "target": "text area" }))],
        2 => vec![("delegate", json!({ "tasks": ["subtask A", "subtask B", "subtask C"] }))],
        3 => vec![("run_powershell", json!({ "command": "Remove-Item C:\\nothing" }))],
        _ => vec![("task_done", json!({ "summary": "E2E finished", "success": true }))],
    }
}

fn qwen(mut s: TcpStream, seen: Arc<Mutex<Seen>>) {
    let mut data = Vec::new();
    let mut buf = [0u8; 65536];
    let (head_end, length) = loop {
        let Ok(n) = s.read(&mut buf) else { return };
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&data[..i]).to_lowercase();
            let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
            break (i + 4, length);
        }
    };
    while data.len() < head_end + length {
        let Ok(n) = s.read(&mut buf) else { return };
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
    }
    if !data.starts_with(b"POST ") {
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
        return;
    }
    let v: Value = serde_json::from_slice(&data[head_end..head_end + length]).unwrap_or_default();
    let mut out = String::new();
    let mut push = |v: Value| out += &format!("data: {v}\n\n");
    let calls = {
        let mut seen = seen.lock().unwrap();
        seen.requests.push(v.clone());
        if v["tools"].is_array() {
            seen.turns += 1;
            reply(seen.turns - 1)
        } else {
            let text = if v.to_string().contains("subtask") { "sub result" } else { r#"{"found":false}"# };
            push(json!({ "choices": [{ "delta": { "content": text } }] }));
            vec![]
        }
    };
    let finish = if calls.is_empty() { "stop" } else { "tool_calls" };
    if !calls.is_empty() {
        push(json!({ "choices": [{ "delta": { "content": "ok" } }] }));
    }
    for (i, (name, args)) in calls.into_iter().enumerate() {
        // 参数分两段发送，覆盖流式拼接
        let args = args.to_string();
        let mut cut = args.len() / 2;
        while !args.is_char_boundary(cut) {
            cut += 1;
        }
        push(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": i, "function": { "name": name, "arguments": &args[..cut] } }] } }] }));
        push(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": i, "function": { "arguments": &args[cut..] } }] } }] }));
    }
    push(json!({ "choices": [{ "delta": {}, "finish_reason": finish }], "usage": { "total_tokens": 100, "prompt_tokens": 90, "completion_tokens": 10 } }));
    out += "data: [DONE]\n\n";
    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
}

fn mock() -> (u16, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Seen>> = Default::default();
    let shared = seen.clone();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let shared = shared.clone();
            std::thread::spawn(move || qwen(s, shared));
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
    std::fs::write(home.join("config.json"), json!({ "apiUrl": format!("http://127.0.0.1:{mock_port}/v1"), "hud": "keep", "userPause": false, "modelId": "hy4-flash" }).to_string()).unwrap();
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
    check("instant command without model", done.is_some_and(|d| d["tokens"] == 0) && seen.lock().unwrap().requests.is_empty(), format!("{ev:?}"));

    let ev = app.task("write a line in notepad and finish");
    let results: Vec<&Value> = ev.iter().filter(|e| e["type"] == "tool_result").collect();
    let labels: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool").filter_map(|e| e["label"].as_str()).collect();
    check("model flow finishes", ev.iter().any(|e| e["type"] == "done" && e["success"] == true && e["summary"] == "E2E finished"), format!("{ev:?}"));
    check("open, type, click succeed", results.iter().filter(|r| r["ok"] == true).count() >= 3, format!("{results:?}"));
    check("several tool calls become separate actions", labels.iter().any(|l| l.starts_with("Type")) && labels.iter().any(|l| l.starts_with("Click")), format!("{labels:?}"));
    check("dangerous command confirmed and denied", ev.iter().any(|e| e["type"] == "confirm") && results.iter().any(|r| r["output"].as_str().is_some_and(|o| o.contains("denied"))), format!("{results:?}"));
    check("events", ["text", "usage", "timing", "screenshot", "observation"].iter().all(|t| ev.iter().any(|e| e["type"] == *t)), String::new());
    {
        let s = seen.lock().unwrap();
        let turns: Vec<&Value> = s.requests.iter().filter(|r| r["tools"].is_array()).collect();
        check("screenshot attached to every step", !turns.is_empty() && turns.iter().all(|r| r["messages"].to_string().contains("data:image/jpeg;base64,")), format!("{} turns", turns.len()));
        check("native tools and streaming", turns.iter().all(|r| r["stream"] == true && r["tools"].as_array().is_some_and(|t| t.len() > 15)), String::new());
        check("thinking off by default, history not resent", turns.first().is_some_and(|r| r["model"] == "qwen3.8-flash" && r["chat_template_kwargs"]["enable_thinking"] == false && r["chat_template_kwargs"]["preserve_thinking"] == false), String::new());
        check("3 sub-tasks answered", s.requests.iter().filter(|r| r["tools"].is_null() && r.to_string().contains("subtask")).count() == 3, String::new());
    }
    let status = app.api("/api/model", None);
    check("Qwen model reported, old Hunyuan id dropped", status["model"] == "qwen3.8-flash", status.to_string());
    let log = app.api("/api/log", None);
    check("execution log, keys masked", log["summary"]["steps"].as_u64().is_some_and(|n| n >= 3) && !log.to_string().contains("sk-saved"), log["summary"].to_string());
    check("history", app.api("/api/history", None)["items"].as_array().is_some_and(|a| a.len() >= 2), String::new());
    let d = app.api("/api/delete", Some(json!({})));
    check("delete conversation", d["ok"] == true && app.api("/api/events?since=0", None)["events"].as_array().is_some_and(Vec::is_empty), d.to_string());
    app.api("/api/window", Some(json!({ "action": "close" })));
    for _ in 0..50 {
        if app.child.try_wait().ok().flatten().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    check("closes cleanly", app.child.try_wait().ok().flatten().is_some(), String::new());
    assert!(failures.is_empty(), "failed: {failures:?}");
}
