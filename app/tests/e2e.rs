//! 端到端自检：启动真实的 nimbus.exe，DeepSeek 接口由本测试按其 SSE 格式（思考内容 + 原生 tool_calls）模拟，
//! 并和真实接口一样：带工具的请求缺少历史 `reasoning_content` 时返回 400。
//! 它验证程序本身（请求、流式解析、执行、连点、确认），不验证模型智力。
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
    /// 主循环与旁路请求的 (请求头, 请求体)
    main: Vec<(String, Value)>,
    side: usize,
    warmed: usize,
    /// 违反 DeepSeek 回传规则的请求数
    rejected: usize,
    ril: Vec<Value>,
}

fn computer(args: Value) -> (&'static str, Value) {
    ("computer_use", args)
}

fn reply(turn: usize) -> Vec<(&'static str, Value)> {
    match turn {
        0 => vec![("open_app", json!({ "target": "notepad" }))],
        // 一张截图下发一串动作：边收边执行
        1 => vec![
            computer(json!({ "action": "type", "text": "Nimbus 5 端到端 OK" })),
            computer(json!({ "action": "left_click", "coordinate": [400, 400], "target": "text area" })),
            computer(json!({ "action": "left_click", "coordinates": [[410, 400], [420, 400], [430, 400], [440, 400], [450, 400]] })),
        ],
        2 => vec![
            computer(json!({ "action": "wait", "time": 0.6 })),
            computer(json!({ "action": "left_click_drag", "coordinate": [400, 450], "coordinate2": [600, 450] })),
            computer(json!({ "action": "scroll", "coordinate": [500, 500], "pixels": -3 })),
            computer(json!({ "action": "key", "keys": ["ctrl", "a"] })),
        ],
        3 => vec![("delegate", json!({ "tasks": ["subtask A", "subtask B", "subtask C"] }))],
        4 => vec![("run_powershell", json!({ "command": "Remove-Item C:\\nothing" }))],
        5 => vec![computer(json!({ "action": "terminate", "status": "success", "text": "E2E finished" }))],
        // 第二个任务：长等待期间追加要求，然后发一条毁灭级命令
        6 => vec![
            ("annotate", json!({ "shapes": [{ "type": "rect", "x": 100, "y": 100, "x2": 300, "y2": 200, "text": "点这里" }, { "type": "arrow", "x": 500, "y": 500, "x2": 300, "y2": 200 }, { "type": "circle", "x": 700, "y": 300 }], "seconds": 5 })),
            computer(json!({ "action": "wait", "time": 2.5 })),
        ],
        7 => vec![("run_powershell", json!({ "command": "format C: /q" }))],
        _ => vec![computer(json!({ "action": "terminate", "status": "success", "text": "E2E finished" }))],
    }
}

/// 模型偶尔的写法偏差：漏写 `</tool_call>`、坐标写成字符串。
fn sloppy(name: &str, args: &Value) -> String {
    let mut args = args.clone();
    for k in ["coordinate", "coordinate2"] {
        if let Some(v) = args.get(k) {
            args[k] = json!(v.to_string());
        }
    }
    format!("\n<tool_call>\n{}\n", json!({ "name": name, "arguments": args }))
}

fn deepseek(mut s: TcpStream, seen: Arc<Mutex<Seen>>) {
    let mut data = Vec::new();
    let mut buf = [0u8; 65536];
    let split = loop {
        let Ok(n) = s.read(&mut buf) else { return };
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
    };
    let head = String::from_utf8_lossy(&data[..split]).into_owned();
    let length: usize = head.lines().find_map(|l| l.split_once(':').filter(|h| h.0.eq_ignore_ascii_case("content-length")).and_then(|h| h.1.trim().parse().ok())).unwrap_or(0);
    while data.len() < split + 4 + length {
        let Ok(n) = s.read(&mut buf) else { return };
        if n == 0 {
            return;
        }
        data.extend_from_slice(&buf[..n]);
    }
    if head.starts_with("GET ") {
        seen.lock().unwrap().warmed += 1;
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}");
        return;
    }
    let body: Value = serde_json::from_slice(&data[split + 4..]).unwrap_or_default();
    let missing = body["tools"].is_array() && body["messages"].as_array().into_iter().flatten().any(|m| m["role"] == "assistant" && !m["reasoning_content"].is_string());
    if missing {
        seen.lock().unwrap().rejected += 1;
        let error = r#"{"error":{"message":"The reasoning_content in the thinking mode must be passed back to the API."}}"#;
        let _ = write!(s, "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{error}", error.len());
        return;
    }
    let thinking = body["thinking"]["type"] == "enabled";
    // RIL 场景：参数分两段下发，中间停 400 ms
    let text_of_body = body.to_string();
    if text_of_body.contains("RIL-FORM") && body["tools"].is_array() {
        let done = body["messages"].as_array().into_iter().flatten().any(|m| m["role"] == "tool");
        seen.lock().unwrap().ril.push(body.clone());
        let parts: &[&str] = if done {
            &[r#"{"action":"terminate","status":"success","text":"RIL finished"}"#]
        } else {
            &[r#"{"program":"click!400,400>click!410,400>cli"#, r#"ck!420,400>click!430,400>type!\"ril\">key!tab"}"#]
        };
        let name = if done { "computer_use" } else { "ril" };
        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n");
        for (i, piece) in parts.iter().enumerate() {
            let chunk = json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "name": if i == 0 { name } else { "" }, "arguments": piece } }] } }] });
            let _ = write!(s, "data: {chunk}\n\n").and_then(|_| s.flush());
            std::thread::sleep(Duration::from_millis(400));
        }
        let end = json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] });
        let _ = write!(s, "data: {end}\n\ndata: [DONE]\n\n");
        return;
    }
    let turn = {
        let mut seen = seen.lock().unwrap();
        if body["messages"][0]["content"].as_str().is_some_and(|c| c.contains("computer_use")) {
            seen.main.push((head, body));
            Some(seen.main.len() - 1)
        } else {
            seen.side += 1;
            None
        }
    };
    // 第 2、4 轮走原生 `tool_calls`，参数分片下发：检验边收边执行
    let native: Vec<(&str, Value)> = match turn {
        Some(t @ (1 | 3)) => reply(t),
        _ => Vec::new(),
    };
    let text = match turn {
        Some(1 | 3) => String::from("Action: 执行下一步"),
        Some(turn) => {
            let mut text = String::from("Action: 执行下一步");
            // 第 3 轮用有偏差的写法回复，检验容错解析与历史改写
            for (name, args) in reply(turn) {
                text += &if turn == 2 { sloppy(name, &args) } else { format!("\n<tool_call>\n{}\n</tool_call>", json!({ "name": name, "arguments": args })) };
            }
            text
        }
        None => "sub result".into(),
    };
    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n");
    if thinking {
        let chunk = json!({ "choices": [{ "delta": { "reasoning_content": "先看屏幕，再行动。" } }] });
        let _ = write!(s, "data: {chunk}\n\n");
    }
    let chars: Vec<char> = text.chars().collect();
    for piece in chars.chunks(12) {
        let chunk = json!({ "choices": [{ "delta": { "content": piece.iter().collect::<String>() } }] });
        if write!(s, "data: {chunk}\n\n").and_then(|_| s.flush()).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    for (index, (name, args)) in native.iter().enumerate() {
        let args: Vec<char> = args.to_string().chars().collect();
        for (part, piece) in args.chunks(9).enumerate() {
            let function = json!({ "name": if part == 0 { *name } else { "" }, "arguments": piece.iter().collect::<String>() });
            let chunk = json!({ "choices": [{ "delta": { "tool_calls": [{ "index": index, "function": function }] } }] });
            if write!(s, "data: {chunk}\n\n").and_then(|_| s.flush()).is_err() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    let usage = json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }], "usage": { "prompt_tokens": 1500, "completion_tokens": 60, "prompt_cache_hit_tokens": 600 } });
    let _ = write!(s, "data: {usage}\n\ndata: [DONE]\n\n");
}

fn mock() -> (u16, Arc<Mutex<Seen>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Seen>> = Default::default();
    let shared = seen.clone();
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let shared = shared.clone();
            std::thread::spawn(move || deepseek(s, shared));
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
    std::fs::write(home.join("config.json"), json!({ "apiUrl": format!("http://127.0.0.1:{mock_port}/v1"), "hud": "keep", "userPause": false, "modelId": "moss-live-1.1", "mossSecret": "00", "dashscopeSecret": "00", "precision": "auto", "coordSpace": "norm" }).to_string()).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let child = std::process::Command::new(env!("CARGO_BIN_EXE_nimbus"))
        .args(["--no-window", "--port", &port.to_string()])
        .env("NIMBUS_HOME", &home)
        .env("NIMBUS_TOKEN", TOKEN)
        .env("DEEPSEEK_API_KEY", "sk-e2e-not-a-real-key")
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
    check("instant command without model", done.is_some() && seen.lock().unwrap().main.is_empty(), format!("{ev:?}"));

    let ev = app.task("记住：我喜欢用记事本");
    check("long-term memory without model", ev.iter().any(|e| e["type"] == "done" && e["success"] == true) && std::fs::read_to_string(home.join("memory.md")).unwrap_or_default().contains("记事本"), format!("{ev:?}"));

    let ev = app.task("write a line in notepad and finish");
    let results: Vec<&Value> = ev.iter().filter(|e| e["type"] == "tool_result").collect();
    let labels: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool").filter_map(|e| e["label"].as_str()).collect();
    check("model flow finishes", ev.iter().any(|e| e["type"] == "done" && e["success"] == true && e["summary"] == "E2E finished"), format!("{ev:?}"));
    check("open, type, click succeed", results.iter().filter(|r| r["ok"] == true).count() >= 3, format!("{results:?}"));
    check("several tool calls become separate actions", labels.iter().any(|l| l.starts_with("Type")) && labels.iter().filter(|l| l.starts_with("Click")).count() >= 6 && labels.iter().any(|l| l.starts_with("Drag")) && labels.iter().any(|l| l.starts_with("Press")), format!("{labels:?}"));
    // 连点：同一回复里后续点击的完成时刻间隔
    let clicks: Vec<u64> = {
        let ids: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool" && e["name"] == "click").filter_map(|e| e["callId"].as_str()).collect();
        ev.iter().filter(|e| e["type"] == "tool_result" && e["callId"].as_str().is_some_and(|i| ids.contains(&i))).filter_map(|e| e["at"].as_u64()).collect()
    };
    let gaps: Vec<u64> = clicks.windows(2).map(|w| w[1] - w[0]).collect();
    println!("click gaps ms: {gaps:?}");
    println!("step 2: failed {:?}", results.iter().filter(|r| r["ok"] == false).collect::<Vec<_>>());
    check("burst clicks 12-35 ms apart", gaps.iter().filter(|&&g| (12..=35).contains(&g)).count() >= 4, format!("{gaps:?}"));
    let usage = ev.iter().find(|e| e["type"] == "usage" && e["step"] == 2);
    println!("step 2: {usage:?}");
    check("first action before the reply ends", usage.is_some_and(|u| u["firstActionMs"].as_u64() < u["elapsed"].as_u64()), format!("{usage:?}"));
    check("dangerous command confirmed and denied", ev.iter().any(|e| e["type"] == "confirm") && results.iter().any(|r| r["output"].as_str().is_some_and(|o| o.contains("denied"))), format!("{results:?}"));
    check("events", ["text", "usage", "timing", "screenshot", "observation"].iter().all(|t| ev.iter().any(|e| e["type"] == *t)), String::new());
    check("tool_call markup hidden in log", ev.iter().filter(|e| e["type"] == "text").all(|e| !e["text"].as_str().unwrap_or("").contains("<tool")), String::new());
    {
        let s = seen.lock().unwrap();
        let first = &s.main[0];
        let last = &s.main[s.main.len() - 1];
        let b = &first.1;
        check("request shape", b["model"] == "deepseek-flash" && b["stream"] == true && b["thinking"]["type"] == "enabled" && b["reasoning_effort"] == "max" && b["tools"][0]["function"]["name"] == "computer_use" && b.get("enable_thinking").is_none() && b.get("vl_high_resolution_images").is_none() && first.0.starts_with("POST /v1/chat/completions") && first.0.contains("Bearer sk-saved"), format!("{} {}", first.0, b["model"]));
        check("reasoning_content always passed back", s.rejected == 0 && last.1.to_string().contains("先看屏幕"), s.rejected.to_string());
        check("memory reaches the system prompt", b["messages"][0]["content"].as_str().is_some_and(|c| c.contains("[Long-term memory]")), String::new());
        check("screenshot sent", b.to_string().contains("data:image/jpeg;base64,"), String::new());
        check("history keeps few screenshots", last.1.to_string().matches("data:image/jpeg").count() <= 9, last.1.to_string().matches("data:image/jpeg").count().to_string());
        let efforts: Vec<&str> = s.main.iter().filter_map(|m| m.1["reasoning_effort"].as_str()).collect();
        // 首步与出错步超级深度；常规步深度思考
        check("effort follows the smart ladder", efforts.first() == Some(&"max") && efforts.contains(&"high"), format!("{efforts:?}"));
        let history = last.1["messages"].as_array().cloned().unwrap_or_default();
        let ids: Vec<&str> = history.iter().flat_map(|m| m["tool_calls"].as_array().into_iter().flatten()).filter_map(|c| c["id"].as_str()).collect();
        let answered: Vec<&str> = history.iter().filter(|m| m["role"] == "tool").filter_map(|m| m["tool_call_id"].as_str()).collect();
        check("native history pairs every call with a result", !ids.is_empty() && ids == answered, format!("{ids:?} {answered:?}"));
        check("action results returned", last.1.to_string().contains("Results:"), String::new());
        let arguments: String = s.main.iter().flat_map(|m| m.1["messages"].as_array().into_iter().flatten()).flat_map(|m| m["tool_calls"].as_array().into_iter().flatten()).filter_map(|c| c["function"]["arguments"].as_str()).collect();
        check("sloppy turn executed and rewritten", arguments.contains("left_click_drag") && !arguments.contains("\"coordinate\":\"["), arguments.clone());
        check("3 sub-tasks answered", s.side >= 3, s.side.to_string());
        check("connection pre-warmed", s.warmed >= 1, s.warmed.to_string());
    }
    let status = app.api("/api/model", None);
    check("DeepSeek-V4.1-Flash-1214 reported with token usage", status["model"] == "DeepSeek-V4.1-Flash-1214" && status["inputTokens"].as_u64().is_some_and(|n| n > 0), status.to_string());
    let log = app.api("/api/log", None);
    check("execution log, keys masked", log["summary"]["steps"].as_u64().is_some_and(|n| n >= 3) && log["summary"]["inputTokens"].as_u64().is_some_and(|n| n > 0) && !log.to_string().contains("sk-saved"), log["summary"].to_string());
    check("history", app.api("/api/history", None)["items"].as_array().is_some_and(|a| a.len() >= 2), String::new());
    // 执行中追加要求 + 毁灭级命令硬拦截
    app.api("/api/reset", Some(json!({})));
    app.api("/api/task", Some(json!({ "task": "wait, then continue" })));
    let clock = Instant::now();
    while clock.elapsed() < Duration::from_secs(20) && seen.lock().unwrap().main.len() < 7 {
        std::thread::sleep(Duration::from_millis(50));
    }
    std::thread::sleep(Duration::from_millis(600));
    app.api("/api/steer", Some(json!({ "text": "also say hello" })));
    let clock = Instant::now();
    let mut ev = Vec::new();
    while clock.elapsed() < Duration::from_secs(40) {
        let d = app.api("/api/events?since=0", None);
        ev = d["events"].as_array().cloned().unwrap_or_default();
        if d["running"] == false {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    check("mid-run steering reaches the model", seen.lock().unwrap().main.iter().any(|m| m.1.to_string().contains("[User update, highest priority] also say hello")), String::new());
    check("guide annotations drawn", ev.iter().any(|e| e["type"] == "tool" && e["name"] == "annotate") && ev.iter().any(|e| e["type"] == "tool_result" && e["ok"] == true), format!("{ev:?}"));
    check("catastrophic command blocked without asking", ev.iter().any(|e| e["output"].as_str().is_some_and(|o| o.contains("Blocked: formatting"))) && !ev.iter().any(|e| e["type"] == "confirm"), format!("{ev:?}"));

    let ev = app.task("RIL-FORM: click the four keys, type, then finish");
    let order: Vec<&str> = ev.iter().filter(|e| e["type"] == "tool").filter_map(|e| e["name"].as_str()).collect();
    check("ril program expands to native actions", order.starts_with(&["click", "click", "click", "click", "type_text", "press_keys"]), format!("{order:?}"));
    let usage = ev.iter().find(|e| e["type"] == "usage" && e["step"] == 1);
    let lead = usage.map(|u| u["elapsed"].as_u64().unwrap_or(0).saturating_sub(u["firstActionMs"].as_u64().unwrap_or(u64::MAX)));
    println!("ril: first action ran {lead:?} ms before the reply ended");
    check("ril runs while the arguments are still arriving", lead.is_some_and(|l| l >= 350), format!("{usage:?}"));
    let done_at: Vec<u64> = ev.iter().filter(|e| e["type"] == "tool_result").filter_map(|e| e["at"].as_u64()).collect();
    println!("ril action gaps ms: {:?}", done_at.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>());
    check("ril task succeeds", ev.iter().any(|e| e["type"] == "done" && e["success"] == true && e["summary"] == "RIL finished"), format!("{ev:?}"));
    {
        let s = seen.lock().unwrap();
        let history = s.ril.last().map(|b| b["messages"].to_string()).unwrap_or_default();
        check("ril history keeps the program and one compact result", history.contains("click!420,400") && history.contains("\"role\":\"tool\"") && !history.contains("Clicked at ("), history.chars().filter(|c| c.is_ascii()).take(0).collect());
    }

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
