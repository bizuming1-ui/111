//! 端到端自检：启动真实的 nimbus.exe，MOSS-VL-Realtime 由本测试按官方事件协议模拟（WebSocket）。
//! 它验证程序本身（协议、推流、解析、执行、确认），不验证模型智力。
//! 会操作桌面，需显式运行：cargo test --release -p nimbus --test e2e -- --ignored --nocapture
#![cfg(windows)]
use nimbus_core::ws;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOKEN: &str = "e2etoken123456";

#[derive(Default)]
struct Seen {
    prompts: Vec<String>,
    frames: usize,
    frames_were_jpeg: bool,
    turns: usize,
}

fn reply(turn: usize) -> String {
    match turn {
        0 => r#"{"do":"open_app","target":"notepad"}"#.into(),
        1 => "{\"do\":\"wait\",\"ms\":600}\n{\"do\":\"type_text\",\"text\":\"Nimbus 3 端到端 OK\"}\n{\"do\":\"click\",\"x\":500,\"y\":500,\"target\":\"text area\"}".into(),
        2 => r#"{"do":"delegate","tasks":["write A","write B","write C"]}"#.into(),
        3 => r#"{"do":"run_powershell","command":"Remove-Item C:\\nothing"}"#.into(),
        _ => r#"{"do":"task_done","summary":"E2E finished","success":true}"#.into(),
    }
}

fn moss(mut s: TcpStream, seen: Arc<Mutex<Seen>>) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if s.read_exact(&mut byte).is_err() {
            return;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let key = head.lines().filter_map(|l| l.split_once(':')).find(|h| h.0.eq_ignore_ascii_case("sec-websocket-key")).map_or("", |h| h.1.trim());
    let upgrade = format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", ws::accept_key(key));
    if s.write_all(upgrade.as_bytes()).is_err() {
        return;
    }
    let send = |s: &mut TcpStream, v: Value| ws::write_frame(s, ws::TEXT, v.to_string().as_bytes()).is_ok();
    send(&mut s, json!({ "type": "session.created" }));
    let (mut message, mut seq, mut turn_id) = (Vec::new(), json!(0), 0u64);
    let mut owed: Option<String> = None;
    while let Ok((fin, opcode, payload)) = ws::read_frame(&mut s, 8 << 20) {
        if opcode == ws::CLOSE {
            break;
        }
        message.extend(payload);
        if !fin {
            continue;
        }
        let data = std::mem::take(&mut message);
        if data.starts_with(&[0xff, 0xd8]) {
            {
                let mut seen = seen.lock().unwrap();
                seen.frames += 1;
                seen.frames_were_jpeg = true;
            }
            send(&mut s, json!({ "type": "input.frame.accepted", "seq_no": seq, "pending_events": 0 }));
            if let Some(text) = owed.take() {
                // 分两段发送，覆盖流式拼接
                let mut cut = text.len() / 2;
                while !text.is_char_boundary(cut) {
                    cut += 1;
                }
                for part in [&text[..cut], &text[cut..]] {
                    send(&mut s, json!({ "type": "response.text.delta", "delta": part, "turn_id": turn_id }));
                }
                send(&mut s, json!({ "type": "response.done", "turn_id": turn_id, "usage": { "cumulative": { "total_tokens": 100 * turn_id, "vision_tokens": 80, "text_input_tokens": 10, "text_output_tokens": 10 } } }));
            }
            continue;
        }
        let v: Value = serde_json::from_slice(&data).unwrap_or_default();
        match v["type"].as_str().unwrap_or("") {
            "session.configure" => {
                send(&mut s, json!({ "type": "session.configured" }));
                send(&mut s, json!({ "type": "session.ready" }));
            }
            "input.frame" => {
                seq = v["seq_no"].clone();
                send(&mut s, json!({ "type": "input.frame.ready", "seq_no": seq }));
            }
            "input.prompt" => {
                let prompt = v["prompt"].as_str().unwrap_or("").to_string();
                turn_id += 1;
                {
                    let mut seen = seen.lock().unwrap();
                    owed = Some(if prompt.starts_with("[Side question") {
                        if prompt.contains("sub") { "sub result".into() } else { r#"{"found":false}"#.into() }
                    } else {
                        seen.turns += 1;
                        reply(seen.turns - 1)
                    });
                    seen.prompts.push(prompt);
                }
                send(&mut s, json!({ "type": "input.prompt.accepted", "seq_no": v["seq_no"] }));
                send(&mut s, json!({ "type": "input.prompt.processed", "seq_no": v["seq_no"], "turn_id": turn_id }));
            }
            "session.abort" => break,
            _ => {}
        }
    }
}

fn mock() -> (u16, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Seen>> = Default::default();
    let shared = seen.clone();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let shared = shared.clone();
            std::thread::spawn(move || moss(s, shared));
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
    std::fs::write(home.join("config.json"), json!({ "mossUrl": format!("ws://127.0.0.1:{mock_port}/v1/realtime"), "hud": "keep", "userPause": false }).to_string()).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_nimbus"))
        .args(["--no-window", "--port", &port.to_string()])
        .env("NIMBUS_HOME", &home)
        .env("NIMBUS_TOKEN", TOKEN)
        .env("MOSS_API_KEY", "sk-e2e-not-a-real-key")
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
    check("instant command without model", done.is_some_and(|d| d["tokens"] == 0) && seen.lock().unwrap().prompts.is_empty(), format!("{ev:?}"));

    let ev = app.task("write a line in notepad and finish");
    let results: Vec<&Value> = ev.iter().filter(|e| e["type"] == "tool_result").collect();
    let labels: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool").filter_map(|e| e["label"].as_str()).collect();
    check("model flow finishes", ev.iter().any(|e| e["type"] == "done" && e["success"] == true && e["summary"] == "E2E finished"), format!("{ev:?}"));
    check("open, type, click succeed", results.iter().filter(|r| r["ok"] == true).count() >= 3, format!("{results:?}"));
    check("several JSON lines become separate actions", labels.iter().any(|l| l.starts_with("Type")) && labels.iter().any(|l| l.starts_with("Click")), format!("{labels:?}"));
    check("dangerous command confirmed and denied", ev.iter().any(|e| e["type"] == "confirm") && results.iter().any(|r| r["output"].as_str().is_some_and(|o| o.contains("denied"))), format!("{results:?}"));
    check("events", ["text", "usage", "timing", "screenshot", "observation"].iter().all(|t| ev.iter().any(|e| e["type"] == *t)), String::new());
    {
        let s = seen.lock().unwrap();
        check("continuous JPEG frames", s.frames_were_jpeg && s.frames >= s.turns * 2, format!("{} frames, {} turns", s.frames, s.turns));
        let full = s.prompts.iter().filter(|p| p.contains("[Tools]")).count();
        check("rules and tools sent once per session", full == 1, format!("{full} of {}", s.prompts.len()));
        check("3 sub-tasks answered", s.prompts.iter().filter(|p| p.starts_with("[Side question") && p.contains("subtask")).count() == 3, String::new());
    }
    let status = app.api("/api/vl", None);
    check("single model reported", status["model"] == "moss-vl-realtime-1.0", status.to_string());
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
