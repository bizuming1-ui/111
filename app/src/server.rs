//! 本地 HTTP 服务（仅回环地址；所有接口需要一次性令牌并校验 Host 头）。接口与原版一致。
use crate::agent::{self, State};
use crate::config::{self, Config};
use crate::tools;
use nimbus_core::text::protect;
use serde_json::{Map, Value, json};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Server {
    pub state: Arc<State>,
    token: String,
    port: u16,
    pub last_seen: Mutex<Instant>,
}

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|h| h.0.eq_ignore_ascii_case(name)).map_or("", |h| &h.1)
    }
    fn query(&self, name: &str) -> &str {
        self.query.iter().find(|h| h.0 == name).map_or("", |h| &h.1)
    }
}

fn read_request(s: &mut TcpStream) -> Option<Request> {
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    let head_end = loop {
        let n = s.read(&mut buf).ok()?;
        if n == 0 {
            return None;
        }
        data.extend_from_slice(&buf[..n]);
        if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if data.len() > 65536 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_string(), first.next()?.to_string());
    let headers: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().into(), v.trim().into())).collect();
    let length: usize = headers.iter().find(|h| h.0.eq_ignore_ascii_case("content-length")).and_then(|h| h.1.parse().ok()).unwrap_or(0);
    if length > 8 << 20 {
        return None;
    }
    let mut body = data[head_end + 4..].to_vec();
    while body.len() < length {
        let n = s.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&buf[..n]);
    }
    let (path, qs) = target.split_once('?').unwrap_or((&target, ""));
    let query = qs.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
    Some(Request { method, path: path.into(), query, headers, body })
}

fn respond(s: &mut TcpStream, status: u16, kind: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status} OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body)).and_then(|_| s.flush());
}

pub fn asset(path: &str) -> Option<&'static [u8]> {
    crate::ASSETS.iter().find(|a| a.0 == path).map(|a| a.1)
}

/// 执行日志：合并流式增量、打码、汇总。
pub fn execution_log(state: &State, c: &Config, tail: usize) -> Value {
    let events = state.events.lock().unwrap().clone();
    let mut timeline: Vec<Map<String, Value>> = Vec::new();
    let mut steps = Vec::new();
    let (mut tasks, mut tools_n, mut failed, mut errors) = (0, 0, 0, 0);
    let mut usage = nimbus_core::qwen::Usage::default();
    let (mut ttft, mut gaps): (Vec<u64>, Vec<u64>) = Default::default();
    let first = events.first().and_then(|e| e["at"].as_u64()).unwrap_or(0);
    let mut previous = first;
    let mut last = first;
    for e in &events {
        let kind = e["type"].as_str().unwrap_or("");
        let at = e["at"].as_u64().unwrap_or(0);
        last = at;
        if matches!(kind, "thinking" | "text") && let Some(open) = timeline.last_mut().filter(|o| o["type"] == kind) {
            let text = format!("{}{}", open["text"].as_str().unwrap_or(""), e["text"].as_str().unwrap_or(""));
            open.insert("text".into(), json!(protect(&text)));
            open.insert("chunks".into(), json!(open["chunks"].as_u64().unwrap_or(1) + 1));
            continue;
        }
        if kind == "tool_pending" {
            continue;
        }
        let mut item = Map::new();
        item.insert("at".into(), json!(at));
        item.insert("gapMs".into(), json!(at.saturating_sub(previous)));
        item.insert("taskMs".into(), json!(at.saturating_sub(first)));
        item.insert("type".into(), json!(kind));
        previous = at;
        if let Some(o) = e.as_object() {
            for (k, v) in o {
                if !matches!(k.as_str(), "seq" | "at" | "type" | "image") {
                    item.insert(k.clone(), v.as_str().map_or_else(|| v.clone(), |s| json!(protect(s))));
                }
            }
        }
        if matches!(kind, "thinking" | "text") {
            item.insert("chunks".into(), json!(1));
        }
        let n = |k: &str| e[k].as_u64().unwrap_or(0);
        match kind {
            "user" => tasks += 1,
            "usage" => {
                steps.push(Value::Object(item.clone()));
                ttft.push(n("ttft"));
                usage.add(nimbus_core::qwen::Usage { input: n("inputTokens"), output: n("outputTokens"), cached: n("cachedTokens") });
            }
            "timing" if n("step") > 1 => gaps.push(n("stepGapMs")),
            "tool" => tools_n += 1,
            "tool_result" if e["ok"] == false => failed += 1,
            "error" => errors += 1,
            _ => {}
        }
        timeline.push(item);
    }
    let total = timeline.len();
    if tail > 0 && total > tail {
        timeline.drain(..total - tail);
    }
    let avg = |v: &[u64]| (!v.is_empty()).then(|| v.iter().sum::<u64>() / v.len() as u64);
    let mut settings = Map::new();
    // 只列白名单里的设置项：Key、业务空间 ID、接口地址不进日志
    for k in ["grid", "speed", "approval", "thinking", "historyImages", "treeChars", "clickIntervalMs", "hiRes", "maxTokens", "frameWidth", "imageQuality", "turnTimeoutSec", "guide", "marker", "eager", "instant", "maxSteps", "smartWait", "fastSettle", "subagents", "precision", "capture", "batch", "userPause", "route", "coordSpace", "originalFrame", "localOcr"] {
        settings.insert(k.into(), c.values.get(k).cloned().unwrap_or(Value::Null));
    }
    let status = if state.pending.lock().unwrap().is_some() { "waiting" } else if state.running.load(Ordering::SeqCst) { "running" } else { "idle" };
    json!({
        "app": "Nimbus", "format": 1, "model": nimbus_core::qwen::MODEL_NAME, "generatedAt": crate::win::local_time("iso"), "session": *state.session.lock().unwrap(), "state": status, "settings": settings,
        "summary": { "tasks": tasks, "steps": steps.len(), "inputTokens": usage.input, "outputTokens": usage.output, "cachedTokens": usage.cached, "costUsd": (usage.usd() * 1e6).round() / 1e6, "tools": tools_n, "failed": failed, "errors": errors,
            "avgTtftMs": avg(&ttft), "durationMs": last - first,
            "avgStepGapMs": avg(&gaps), "maxStepGapMs": gaps.iter().max() },
        "steps": steps, "total": total, "timeline": timeline
    })
}

impl Server {
    fn api(&self, r: &Request) -> Result<(u16, Value), String> {
        let state = &self.state;
        let body: Value = if r.body.is_empty() { json!({}) } else { serde_json::from_slice(&r.body).map_err(|e| format!("Bad request: {e}"))? };
        let text = |k: &str| body[k].as_str().unwrap_or("").to_string();
        let running = || state.running.load(Ordering::SeqCst);
        let ok = Ok((200, json!({ "ok": true })));
        let fail = |status: u16, e: &str| Ok((status, json!({ "error": e })));
        match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/api/events") => {
                let since: usize = r.query("since").parse().unwrap_or(0);
                // 先读运行状态再取事件，保证 running=false 时结束事件一定已在本批或之前
                let is = running();
                let events = state.events.lock().unwrap();
                let slice: Vec<Value> = events.iter().skip(since).take(400).cloned().collect();
                Ok((200, json!({ "events": slice, "running": is })))
            }
            ("GET", "/api/log") => Ok((200, execution_log(state, &Config::load(), r.query("tail").parse().unwrap_or(0)))),
            ("POST", "/api/delete") => {
                if running() {
                    state.stop.store(true, Ordering::SeqCst);
                    return Ok((200, json!({ "ok": false, "stopping": true })));
                }
                if let Some(m) = state.memory.lock().unwrap().as_ref() {
                    m.delete();
                }
                let removed = config::remove_history(&state.session.lock().unwrap().clone());
                state.reset();
                Ok((200, json!({ "ok": true, "removed": removed })))
            }
            ("GET", "/api/live") => {
                let mut l = state.live.lock().unwrap();
                l.viewed = Some(Instant::now());
                let mut d = json!({ "seq": 0, "streaming": l.active });
                if let Some(at) = l.at.filter(|_| !l.thumb.is_empty()) {
                    d["seq"] = json!(l.seq);
                    d["change"] = json!(l.change);
                    d["ageMs"] = json!(at.elapsed().as_millis() as u64);
                    if r.query("since").parse().ok() != Some(l.seq) {
                        d["image"] = json!(if r.query("full") == "1" && !l.full.is_empty() { &l.full } else { &l.thumb });
                    }
                }
                Ok((200, d))
            }
            ("GET", "/api/config") => Ok((200, Config::load().public())),
            ("POST", "/api/config") => {
                config::save(&body)?;
                ok
            }
            ("GET", "/api/library") => Ok((200, config::library(&Config::load()))),
            ("POST", "/api/library/install") => {
                let kind = text("kind");
                config::item_file(&kind)?;
                let content = if !text("catalog").is_empty() {
                    config::catalog_content(&kind, &text("catalog"))?
                } else if !text("url").is_empty() {
                    config::fetch_remote(&text("url"), &kind)?
                } else {
                    text("content")
                };
                if body["preview"] == true {
                    return Ok((200, json!({ "content": content })));
                }
                Ok((200, json!({ "ok": true, "name": config::install(&kind, &content)? })))
            }
            ("POST", "/api/library/remove") => {
                if running() {
                    return fail(409, "A task is running");
                }
                config::remove_item(&text("kind"), &text("name")).and(ok)
            }
            ("GET", "/api/history") => Ok((200, json!({ "items": config::history().into_iter().filter(|h| h["task"].as_str().is_some_and(|t| !t.is_empty())).collect::<Vec<_>>() }))),
            ("POST", "/api/task") => {
                let task = text("task").trim().to_string();
                if task.is_empty() {
                    return fail(400, "Task is empty");
                }
                match start_task(state, task, Config::load()) {
                    Ok(()) => ok,
                    Err((status, e)) => fail(status, &e),
                }
            }
            ("GET", "/api/model") => {
                let s = crate::model::status();
                let c = Config::load();
                Ok((200, json!({ "model": nimbus_core::qwen::MODEL_NAME, "configured": !c.api_key.is_empty(), "state": s.state, "requests": s.requests, "ttftMs": s.ttft_ms, "elapsedMs": s.elapsed_ms, "uploadKb": s.upload_kb, "inputTokens": s.usage.input, "outputTokens": s.usage.output, "costUsd": (s.usage.usd() * 1e6).round() / 1e6, "error": s.error, "route": crate::net::route(), "capture": if crate::capture::poll().is_some() { "DXGI" } else { "GDI" } })))
            }
            // 执行中追加要求：冻结尚未执行的动作，下一步按新要求重新规划
            ("POST", "/api/steer") => {
                let t = nimbus_core::text::cut(text("text").trim(), 1000);
                if t.is_empty() || !running() {
                    return fail(409, "No running task");
                }
                state.event("steer", json!({ "text": t }));
                state.steer.lock().unwrap().push(t);
                ok
            }
            // 用户开始打字时预热连接
            ("POST", "/api/warm") => {
                crate::model::preconnect(&Config::load());
                ok
            }
            ("POST", "/api/stop") => {
                state.stop.store(true, Ordering::SeqCst);
                ok
            }
            ("POST", "/api/reply") => {
                let id = text("id");
                if !id.is_empty() && state.pending.lock().unwrap().as_deref() == Some(id.as_str()) {
                    *state.reply.lock().unwrap() = Some((id, body["approved"] == true, text("text")));
                }
                ok
            }
            ("POST", "/api/reset") => {
                if running() {
                    return fail(409, "A task is running");
                }
                state.reset();
                ok
            }
            ("POST", "/api/window") => {
                match text("action").as_str() {
                    "close" => {
                        state.stop.store(true, Ordering::SeqCst);
                        state.quit.store(true, Ordering::SeqCst);
                    }
                    a @ ("minimize" | "zoom") => tools::set_window_state(a),
                    _ => {}
                }
                ok
            }
            _ => fail(404, "not found"),
        }
    }

    fn handle(&self, mut s: TcpStream) {
        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
        let Some(r) = read_request(&mut s) else { return };
        let host = r.header("Host");
        // 防 DNS 重绑定
        if host != format!("localhost:{}", self.port) && host != format!("127.0.0.1:{}", self.port) {
            return respond(&mut s, 403, "application/json", br#"{"error":"forbidden"}"#);
        }
        *self.last_seen.lock().unwrap() = Instant::now();
        let page = match r.path.as_str() {
            "/" => Some(("ui/index.html", "text/html; charset=utf-8")),
            "/app.css" => Some(("ui/app.css", "text/css; charset=utf-8")),
            "/app.js" => Some(("ui/app.js", "text/javascript; charset=utf-8")),
            _ => None,
        };
        if r.method == "GET" && let Some((file, kind)) = page {
            return respond(&mut s, 200, kind, asset(file).unwrap_or_default());
        }
        if !r.path.starts_with("/api/") {
            return respond(&mut s, 404, "application/json", br#"{"error":"not found"}"#);
        }
        if r.header("X-Nimbus-Token") != self.token {
            return respond(&mut s, 401, "application/json", br#"{"error":"unauthorized"}"#);
        }
        let (status, value) = self.api(&r).unwrap_or_else(|e| (500, json!({ "error": e })));
        respond(&mut s, status, "application/json; charset=utf-8", value.to_string().as_bytes());
    }
}

pub fn bind(port: u16) -> Result<(TcpListener, u16), String> {
    let l = TcpListener::bind(("127.0.0.1", port)).map_err(|e| format!("Cannot listen on 127.0.0.1:{port}: {e}"))?;
    let port = l.local_addr().map_err(|e| e.to_string())?.port();
    Ok((l, port))
}

fn start_task(state: &Arc<State>, task: String, c: Config) -> Result<(), (u16, String)> {
    // 本地能直接执行的单步指令不需要模型
    let instant = c.flag("instant") && nimbus_core::text::instant(&task).is_some();
    if c.api_key.is_empty() && !instant {
        return Err((400, "Enter your DashScope API Key in Settings first".into()));
    }
    if state.running.swap(true, Ordering::SeqCst) {
        return Err((409, "A task is already running".into()));
    }
    state.stop.store(false, Ordering::SeqCst);
    state.steer.lock().unwrap().clear();
    let state = state.clone();
    std::thread::spawn(move || agent::run_task(task, state, c));
    Ok(())
}

/// 待机保温：空闲时让到模型服务的连接一直热着，下一个任务不必现握手。
/// 只请求 `/models`，不发屏幕、不消耗 Token。`NIMBUS_STANDBY=off` 关闭。
fn standby(state: Arc<State>) {
    if std::env::var("NIMBUS_STANDBY").is_ok_and(|v| v == "off") {
        return;
    }
    std::thread::spawn(move || {
        while !state.quit.load(Ordering::SeqCst) {
            // preconnect 把 20 秒内的握手视为仍然新鲜
            std::thread::sleep(Duration::from_secs(25));
            if !state.running.load(Ordering::SeqCst) {
                // 顺带收掉积压的桌面更新（锁屏等导致会话失效时在空闲期就重建），下一个任务直接可用
                let _ = crate::vision::grab();
                crate::model::preconnect(&Config::load());
            }
        }
    });
}

/// 运行直到收到关闭请求，或窗口关闭且 75 秒无人轮询。
pub fn serve(listener: TcpListener, port: u16, token: String, mut browser: Option<std::process::Child>) {
    let state = Arc::new(State::new());
    crate::vision::start_live(state.live.clone());
    crate::input_watch::start();
    let server = Arc::new(Server { state: state.clone(), token, port, last_seen: Mutex::new(Instant::now()) });
    let _ = listener.set_nonblocking(true);
    standby(state.clone());
    // 截屏管线（DXGI 会话与首帧对照，最长近 1 秒）提前建好，第一个任务不为它等待
    std::thread::spawn(|| {
        let _ = crate::vision::grab();
    });
    while !state.quit.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                let server = server.clone();
                std::thread::spawn(move || server.handle(stream));
            }
            Err(_) => std::thread::sleep(Duration::from_millis(10)),
        }
        if let Some(b) = browser.as_mut() && matches!(b.try_wait(), Ok(Some(_))) && server.last_seen.lock().unwrap().elapsed() > Duration::from_secs(75) && !state.running.load(Ordering::SeqCst) {
            break;
        }
    }
    state.stop.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(200));
    if let Some(mut b) = browser && state.quit.load(Ordering::SeqCst) && let Some(own) = tools::own_window() {
        #[cfg(windows)]
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(crate::win::hwnd(own.handle)), windows::Win32::UI::WindowsAndMessaging::WM_CLOSE, Default::default(), Default::default());
        }
        #[cfg(not(windows))]
        {
            let _ = (own, b.kill());
        }
        let _ = b.try_wait();
    }
}
