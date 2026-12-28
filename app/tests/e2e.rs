//! 端到端自检：启动真实的 nimbus.exe，MOSS-Live-1.1 由本测试按其 WebSocket 协议模拟。
//! 它验证程序本身（协议、推流、解析、执行、确认、挂断停止计费），不验证模型智力。
//! 会操作桌面，需显式运行：cargo test --release -p nimbus --test e2e -- --ignored --nocapture
#![cfg(windows)]
use nimbus_core::ws;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const TOKEN: &str = "e2etoken123456";
const RESERVED: [&str; 3] = ["wait", "recall", "delegate"];

#[derive(Default)]
struct Seen {
    /// 客户端发来的全部事件（带会话序号）
    events: Vec<(usize, Value)>,
    sessions: usize,
    turns: usize,
}

impl Seen {
    fn count(&self, action: &str) -> usize {
        self.events.iter().filter(|e| e.1["action"] == action).count()
    }
}

fn reply(turn: usize) -> Vec<(&'static str, Value)> {
    match turn {
        0 => vec![("open_app", json!({ "target": "notepad" }))],
        // 一次调用带一串动作
        1 => vec![("act", json!({ "steps": [{ "do": "wait", "ms": 600 }, { "do": "type_text", "text": "Nimbus 4 端到端 OK" }, { "do": "click", "x": 500, "y": 500, "target": "text area" }] }))],
        2 => vec![("delegate", json!({ "tasks": ["subtask A", "subtask B", "subtask C"] }))],
        3 => vec![("run_powershell", json!({ "command": "Remove-Item C:\\nothing" }))],
        _ => vec![("task_done", json!({ "summary": "E2E finished", "success": true }))],
    }
}

fn moss(mut s: TcpStream, seen: Arc<Mutex<Seen>>) {
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
        let Ok(n) = s.read(&mut buf) else { return };
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
    }
    let head = String::from_utf8_lossy(&data).into_owned();
    let Some(key) = head.lines().find_map(|l| l.split_once(':').filter(|h| h.0.eq_ignore_ascii_case("sec-websocket-key")).map(|h| h.1.trim().to_string())) else {
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
        return;
    };
    if write!(s, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", ws::accept_key(&key)).is_err() {
        return;
    }
    let (mut session, mut tools, mut run) = (0, false, 0);
    let send = |s: &mut TcpStream, action: &str, data: Value| {
        let _ = ws::write_frame(s, ws::TEXT, json!({ "action": action, "data": data }).to_string().as_bytes());
    };
    let mut message = Vec::new();
    loop {
        let Ok((fin, opcode, payload)) = ws::read_frame(&mut s, 32 << 20) else { return };
        match opcode {
            ws::CLOSE => return,
            ws::PING => {
                let _ = ws::write_frame(&mut s, ws::PONG, &payload);
                continue;
            }
            ws::PONG => continue,
            _ => message.extend(payload),
        }
        if !fin {
            continue;
        }
        let v: Value = serde_json::from_slice(&std::mem::take(&mut message)).unwrap_or_default();
        if v["action"] == "attach_session" {
            let mut seen = seen.lock().unwrap();
            seen.sessions += 1;
            session = seen.sessions;
        }
        seen.lock().unwrap().events.push((session, v.clone()));
        match v["action"].as_str().unwrap_or("") {
            "attach_session" => send(&mut s, "session_attached", json!({ "session_id": format!("s{session}") })),
            // 模拟实机日志里的拒绝：个别工具名不被接受，整条更新失败
            "session.update" => {
                let names: Vec<&str> = v["session"]["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect();
                if names.iter().any(|n| RESERVED.contains(n)) {
                    send(&mut s, "session.updated", json!({ "error": "invalid session configuration" }));
                } else {
                    if v["session"]["tools"].is_array() {
                        tools = !names.is_empty();
                    }
                    send(&mut s, "session.updated", json!({ "error": "" }));
                }
            }
            "conversation.item.create" => send(&mut s, "conversation.item.created", json!({ "item": v["item"] })),
            "response.create" => {
                run += 1;
                let id = format!("run{run}");
                send(&mut s, "response.created", json!({ "run_id": id, "client_event_id": v["event_id"] }));
                send(&mut s, "response.audio.context", json!({ "run_id": id, "turn_id": "t", "chunk_id": "1" }));
                let _ = ws::write_frame(&mut s, ws::BINARY, &[0; 64]);
                send(&mut s, "output.transcript.updated", json!({ "run_id": id, "text": if tools { "好" } else { "sub result" } }));
                if tools {
                    let turn = {
                        let mut seen = seen.lock().unwrap();
                        seen.turns += 1;
                        seen.turns - 1
                    };
                    for (i, (name, args)) in reply(turn).into_iter().enumerate() {
                        let name = if RESERVED.contains(&name) { format!("pc_{name}") } else { name.to_string() };
                        send(&mut s, "response.function_call_arguments.done", json!({ "call_id": format!("c{turn}_{i}"), "name": name, "arguments": args.to_string() }));
                    }
                    send(&mut s, "response.done", json!({ "response": { "output": [] } }));
                }
                send(&mut s, "response.audio.done", json!({ "run_id": id }));
                send(&mut s, "response.ended", json!({ "run_id": id, "status": "completed" }));
            }
            "session.close" => {
                send(&mut s, "session.closed", json!({ "usage": { "total_duration_ms": 1000 } }));
                return;
            }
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
    std::fs::write(home.join("config.json"), json!({ "apiUrl": format!("http://127.0.0.1:{mock_port}/v1"), "hud": "keep", "userPause": false, "modelId": "qwen3.8-flash" }).to_string()).unwrap();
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
    check("instant command without model", done.is_some_and(|d| d["billedMs"] == 0) && seen.lock().unwrap().sessions == 0, format!("{ev:?}"));

    let ev = app.task("write a line in notepad and finish");
    let results: Vec<&Value> = ev.iter().filter(|e| e["type"] == "tool_result").collect();
    let labels: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool").filter_map(|e| e["label"].as_str()).collect();
    check("model flow finishes", ev.iter().any(|e| e["type"] == "done" && e["success"] == true && e["summary"] == "E2E finished"), format!("{ev:?}"));
    check("open, type, click succeed", results.iter().filter(|r| r["ok"] == true).count() >= 3, format!("{results:?}"));
    check("several tool calls become separate actions", labels.iter().any(|l| l.starts_with("Type")) && labels.iter().any(|l| l.starts_with("Click")), format!("{labels:?}"));
    check("rejected tool names renamed", seen.lock().unwrap().events.iter().any(|e| e.1["session"]["tools"].as_array().is_some_and(|t| t.iter().any(|t| t["name"] == "pc_delegate"))), String::new());
    check("dangerous command confirmed and denied", ev.iter().any(|e| e["type"] == "confirm") && results.iter().any(|r| r["output"].as_str().is_some_and(|o| o.contains("denied"))), format!("{results:?}"));
    check("events", ["text", "usage", "timing", "screenshot", "observation"].iter().all(|t| ev.iter().any(|e| e["type"] == *t)), String::new());
    {
        let s = seen.lock().unwrap();
        let main: Vec<usize> = s.events.iter().filter(|e| e.1["session"]["tools"].as_array().is_some_and(|t| t.len() > 15)).map(|e| e.0).collect();
        let items: Vec<&Value> = s.events.iter().filter(|e| main.contains(&e.0)).map(|e| &e.1["item"]).collect();
        check("screenshot sent as input_image", items.iter().any(|i| i.to_string().contains("data:image/jpeg;base64,")), String::new());
        check("tool results returned", items.iter().filter(|i| i["type"] == "function_call_output").count() >= 4, String::new());
        check("audio acknowledged, microphone never opened", s.count("playback.chunk.completed") > 0 && s.count("mic_state") == 0, String::new());
        check("3 sub-tasks answered in side sessions", s.sessions >= 4, s.sessions.to_string());
        check("every session closed (billing stops)", s.count("session.close") == s.count("attach_session"), format!("{} attach, {} close", s.count("attach_session"), s.count("session.close")));
    }
    let status = app.api("/api/model", None);
    check("MOSS model reported, old Qwen id dropped", status["model"] == "moss-live-1.1", status.to_string());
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
