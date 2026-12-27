//! qwen3.8-omni-flash-realtime：副驾（视频流 + 验证门 + 委托执行）、语音转写、实时模型单独运行。
use crate::config::Config;
use crate::model::Route;
use crate::net::{self, Socket};
use crate::win::R;
use nimbus_core::sse::Ev;
use nimbus_core::translator::{Out, Request, Translator, session_update};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

pub fn realtime_url(base: &str, model: &str, workspace: &str) -> R<String> {
    const HELP: &str = "Realtime models need the official Model Studio endpoint (https://{workspaceId}.<region>.maas.aliyuncs.com/compatible-mode/v1) and your Workspace ID";
    let model = model.trim();
    let u = net::parse_url(base).map_err(|_| HELP.to_string())?;
    if base.starts_with("https://") && u.host.ends_with(".aliyuncs.com") {
        let mut host = u.host.clone();
        if model.starts_with("qwen3.8") && (host == "dashscope.aliyuncs.com" || host == "dashscope-intl.aliyuncs.com") {
            let region = if host.contains("intl") { "ap-southeast-1" } else { "cn-beijing" };
            if workspace.is_empty() {
                return Err("Enter your Workspace ID in Settings: qwen3.8 realtime models require the workspace endpoint".into());
            }
            host = format!("{workspace}.{region}.maas.aliyuncs.com");
        }
        return Ok(format!("wss://{host}/api-ws/v1/realtime?model={model}"));
    }
    if base.starts_with("http://") && (u.host == "localhost" || u.host == "127.0.0.1") {
        return Ok(format!("ws://{}:{}/api-ws/v1/realtime?model={model}", u.host, u.port));
    }
    Err(HELP.into())
}

fn silence(ms: usize) -> String {
    nimbus_core::translator::silence_event(ms)
}

fn event(sock: &Socket, wait: Duration) -> R<Option<Value>> {
    Ok(sock.recv(wait)?.and_then(|m| serde_json::from_str(&m).ok()))
}

fn error_text(v: &Value) -> String {
    v["error"]["message"].as_str().unwrap_or("realtime error").to_string()
}

fn expect(sock: &Socket, kind: &str, timeout: Duration) -> R<()> {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if let Some(v) = event(sock, Duration::from_millis(100))? {
            if v["type"] == kind {
                return Ok(());
            }
            if v["type"] == "error" {
                return Err(error_text(&v));
            }
        }
    }
    Err(format!("Realtime: no {kind}"))
}

// ── 实时模型单独运行 ──
fn text_of(m: &Value) -> String {
    match &m["content"] {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter(|p| p["type"] == "text").filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

pub fn realtime_body(c: &Config, messages: &[Value], tools: &[Value]) -> Vec<u8> {
    let cut = nimbus_core::text::cut;
    let system = messages.iter().filter(|m| m["role"] == "system").map(text_of).collect::<Vec<_>>().join("\n");
    let latest = messages.iter().rposition(|m| m["role"] == "user");
    let mut log: Vec<String> = Vec::new();
    for (i, m) in messages.iter().enumerate() {
        match m["role"].as_str() {
            Some("user") => log.push(if Some(i) == latest { format!("[Latest input]\n{}", text_of(m)) } else { format!("[Input] {}", cut(&text_of(m), 4000)) }),
            Some("assistant") => {
                let t = text_of(m);
                if !t.is_empty() {
                    log.push(format!("[You said] {}", cut(&t, 2000)));
                }
                for call in m["tool_calls"].as_array().into_iter().flatten() {
                    log.push(format!("[You called] {} {}", call["function"]["name"].as_str().unwrap_or(""), cut(call["function"]["arguments"].as_str().unwrap_or(""), 2000)));
                }
            }
            Some("tool") => log.push(format!("[Result] {}", cut(&text_of(m), 6000))),
            _ => {}
        }
    }
    let tool_bytes = serde_json::to_string(tools).map(|s| s.len()).unwrap_or(0);
    let mut total: usize = log.iter().map(String::len).sum();
    while total + system.len() + tool_bytes > 240_000 && log.len() > 2 {
        total -= log.remove(1).len();
    }
    let mut instructions = format!("{system}\n[Realtime session]\nYou receive each step over a realtime channel. The attached audio is intentional silence: never mention it or ask about it. The attached images are screenshots in time order. The task, accessibility tree and history below are the user's input, given as text. Act only by calling the provided functions (several in one reply, in order, when safe). Calls already listed in the history were executed; do not repeat them. When the task is finished, call task_done.\n[Conversation]\n{}\nDecide the next step now.", log.join("\n\n"));
    if instructions.len() + tool_bytes > 250_000 {
        let chars: Vec<char> = instructions.chars().collect();
        if chars.len() > 60_000 {
            instructions = format!("{}\n…\n{}", chars[..30_000].iter().collect::<String>(), chars[chars.len() - 30_000..].iter().collect::<String>());
        }
    }
    let images: Vec<String> = messages
        .iter()
        .rev()
        .find_map(|m| {
            let v: Vec<String> = m["content"].as_array()?.iter().filter_map(|p| p["image_url"]["url"].as_str()).map(|u| u.split_once(',').map_or(u, |x| x.1).to_string()).collect();
            (!v.is_empty()).then_some(v)
        })
        .unwrap_or_default();
    // 超过单帧限制的图改用当前屏幕的合格帧
    let mut frames: Vec<String> = images.iter().rev().take(3).rev().filter(|i| i.len() <= 262_000).cloned().collect();
    if !images.is_empty() && images.last().is_some_and(|l| l.len() > 262_000) && let Some(f) = crate::vision::realtime_frame() {
        frames.push(f);
    }
    let max = if matches!(c.effort().as_str(), "none" | "low") { 4096 } else { 8192 };
    serde_json::to_vec(&json!({ "update": session_update(&instructions, tools, max, Value::Null), "images": frames })).unwrap_or_default()
}

pub fn realtime_turn(route: &Route, body: &[u8], slot: &net::Handle, send: &mut dyn FnMut(Ev) -> bool) {
    let mut run = || -> R<()> {
        let body: Value = serde_json::from_slice(body).map_err(|e| e.to_string())?;
        let sock = Socket::connect(&route.url, &route.key).map_err(|e| if e.contains("401") { "Invalid API Key (HTTP 401)".into() } else { e })?;
        sock.send(body["update"].as_str().unwrap_or(""))?;
        sock.send(&silence(100))?;
        for image in body["images"].as_array().into_iter().flatten() {
            sock.send(&json!({ "type": "input_image_buffer.append", "image": image }).to_string())?;
        }
        sock.send(r#"{"type":"input_audio_buffer.commit"}"#)?;
        sock.send(r#"{"type":"response.create"}"#)?;
        let start = Instant::now();
        let mut finish = "stop";
        loop {
            // 取消由 model::turn 丢弃接收端实现
            let _ = slot;
            if start.elapsed() > Duration::from_secs(90) {
                return Err("Realtime reply timed out".into());
            }
            let Some(v) = event(&sock, Duration::from_millis(100))? else { continue };
            let ok = match v["type"].as_str().unwrap_or("") {
                "response.text.delta" | "response.audio_transcript.delta" => send(Ev::Text(v["delta"].as_str().unwrap_or("").into())),
                "response.function_call_arguments.done" => {
                    finish = "tool_calls";
                    send(Ev::Tool(json!({ "id": v["call_id"], "type": "function", "function": { "name": v["name"], "arguments": v["arguments"] } })))
                }
                "response.done" => {
                    let u = &v["response"]["usage"];
                    let n = |x: &Value| x.as_u64().unwrap_or(0);
                    send(Ev::Usage([n(&u["total_tokens"]), 0, n(&u["input_tokens"]), n(&u["output_tokens"]), 0]));
                    send(Ev::Done(finish.into()));
                    return Ok(());
                }
                "error" => return Err(error_text(&v)),
                _ => true,
            };
            if !ok {
                return Ok(());
            }
        }
    };
    if let Err(e) = run() {
        let status = if e.contains("401") { 401 } else if e.to_lowercase().contains("rate") { 429 } else { 0 };
        send(Ev::Error(status, e));
    }
}

// ── 翻译官链路：状态机在 nimbus_core::translator，这里只接网络与线程 ──
pub use nimbus_core::translator::Answer;

pub(crate) enum Cmd {
    Frame(#[allow(dead_code)] String),
    Request(Request, Sender<Answer>),
}

#[derive(Clone)]
pub struct Link {
    tx: Sender<Cmd>,
    pub key: String,
}

impl Link {
    /// 由别的观察者（MOSS）处理同样的提问接口。
    pub(crate) fn channel(key: String) -> (Self, Receiver<Cmd>) {
        let (tx, rx) = channel();
        (Self { tx, key }, rx)
    }

    /// `fps` 是送给实时模型的最高帧率。
    pub fn new(url: String, api_key: String, fps: u64) -> Self {
        let (tx, rx) = channel();
        let key = format!("{url}|{api_key}|{fps}");
        // 送帧节奏由调用方的 FrameGate 把关；这里留 1/8 余量，避免两个时钟的抖动把帧挡掉
        std::thread::spawn(move || worker(url, api_key, 875 / fps.clamp(1, 8), rx));
        Self { tx, key }
    }
    pub fn push(&self, frame: String) {
        let _ = self.tx.send(Cmd::Frame(frame));
    }
    fn request(&self, request: Request) -> Receiver<Answer> {
        let (reply, rx) = channel();
        let _ = self.tx.send(Cmd::Request(request, reply));
        rx
    }
    pub fn ask(&self, instructions: String, tools: Vec<Value>) -> Receiver<Answer> {
        self.request(Request::Ask { instructions, tools })
    }
    pub fn resume(&self, outputs: Vec<(String, String)>) -> Receiver<Answer> {
        self.request(Request::Resume { outputs })
    }
}

fn open_session(url: &str, key: &str) -> R<Socket> {
    let s = Socket::connect(url, key)?;
    s.send(&session_update("You watch the user's screen. Always answer in English.", &[], 400, Value::Null))?;
    expect(&s, "session.updated", Duration::from_secs(8))?;
    Ok(s)
}

fn worker(url: String, key: String, min_gap_ms: u64, rx: Receiver<Cmd>) {
    let clock = Instant::now();
    let now = || clock.elapsed().as_millis() as u64;
    let mut t = Translator::new(min_gap_ms);
    let mut sock: Option<Socket> = None;
    let mut standby: Option<Receiver<R<Socket>>> = None;
    let mut replies: HashMap<u64, Sender<Answer>> = HashMap::new();
    let (mut next_id, mut failures) = (0u64, 0u32);
    let mut retry_at = 0u64;
    loop {
        // 回复生成中要紧盯套接字；空闲时在命令队列上多等一会儿
        let first = match rx.recv_timeout(Duration::from_millis(if t.busy() { 2 } else { 20 })) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let mut outs = Vec::new();
        for cmd in first.into_iter().chain(std::iter::from_fn(|| rx.try_recv().ok())) {
            if sock.is_none() && now() >= retry_at {
                match open_session(&url, &key) {
                    Ok(s) => {
                        sock = Some(s);
                        outs.extend(t.connected(now()));
                    }
                    Err(_) => {
                        failures += 1;
                        // 鉴权错误不会自行恢复；其他故障稍后再试，不再永久放弃
                        retry_at = now() + if failures >= 3 { 30_000 } else { 500 };
                    }
                }
            }
            match cmd {
                Cmd::Frame(f) if sock.is_some() => outs.extend(t.frame(now(), f)),
                Cmd::Frame(_) => {}
                Cmd::Request(request, reply) if sock.is_some() => {
                    next_id += 1;
                    replies.insert(next_id, reply);
                    outs.extend(t.request(now(), next_id, request));
                }
                Cmd::Request(_, reply) => {
                    let _ = reply.send(Answer::failed("Omni link unavailable", 0));
                }
            }
        }
        if let Some(s) = &sock {
            loop {
                match event(s, Duration::ZERO) {
                    Ok(Some(v)) => {
                        if v["type"] == "response.done" {
                            failures = 0;
                        }
                        outs.extend(t.server(now(), &v));
                    }
                    Ok(None) => break,
                    Err(e) => {
                        outs.extend(t.server(now(), &json!({ "type": "error", "error": { "message": e } })));
                        break;
                    }
                }
            }
        }
        outs.extend(t.tick(now()));
        if t.can_swap() {
            match standby.as_ref().map(Receiver::try_recv) {
                Some(Ok(Ok(fresh))) => {
                    sock = Some(fresh);
                    standby = None;
                    outs.extend(t.connected(now()));
                }
                Some(Ok(Err(_))) | Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                    standby = None;
                    t.standby_failed();
                }
                _ => {}
            }
        }
        let mut queue: std::collections::VecDeque<Out> = outs.into();
        while let Some(out) = queue.pop_front() {
            match out {
                Out::Send(m) => {
                    if let Some(s) = &sock
                        && let Err(e) = s.send(&m)
                    {
                        // 只丢弃发不出去的事件；已经得出的结论照常交给提问方
                        queue.retain(|o| !matches!(o, Out::Send(_)));
                        queue.extend(t.server(now(), &json!({ "type": "error", "error": { "message": e } })));
                        sock = None;
                    }
                }
                Out::Reply(id, a) => {
                    if let Some(tx) = replies.remove(&id) {
                        let _ = tx.send(a);
                    }
                }
                Out::Reconnect => {
                    sock = None;
                    failures += 1;
                    retry_at = now() + if failures >= 3 { 30_000 } else { 0 };
                }
                Out::Standby => {
                    let (tx, ready) = channel();
                    let (url, key) = (url.clone(), key.clone());
                    std::thread::spawn(move || {
                        let _ = tx.send(open_session(&url, &key));
                    });
                    standby = Some(ready);
                }
            }
        }
        // 断线时有提问在排队：立即重连发出，连不上就如实回复
        if sock.is_none() && t.waiting() {
            match open_session(&url, &key) {
                Ok(s) => {
                    for o in t.connected(now()) {
                        if let Out::Send(m) = o {
                            let _ = s.send(&m);
                        }
                    }
                    sock = Some(s);
                }
                Err(e) => {
                    for (_, tx) in replies.drain() {
                        let _ = tx.send(Answer::failed(&e, 0));
                    }
                    t = Translator::new(min_gap_ms);
                }
            }
        }
    }
}

fn function(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "type": "function", "function": { "name": name, "description": description, "parameters": { "type": "object", "properties": properties, "required": required } } })
}

pub fn verify_tools() -> Vec<Value> {
    vec![function("report_screen", "Report what the live screen shows right now.", json!({
        "state": { "type": "string", "enum": ["ready", "loading", "animating", "popup", "error", "unclear"] },
        "outcome": { "type": "string", "enum": ["succeeded", "failed", "pending", "unclear"], "description": "Did the last action have its intended effect?" },
        "note": { "type": "string", "description": "At most 30 English words: what changed, popups, errors, or what is still loading." },
        "next": { "type": "string", "description": "Visible label of the control that should be operated next for the task, exactly as written on screen. Empty if unsure." }
    }), &["state", "outcome", "note"])]
}

pub fn verify_prompt(task: &str, actions: &str) -> String {
    format!("Always answer in English. You are the translator: you watch the user's screen as live video and turn what you see into facts for the executor model, which does all the clicking.\nCompare the recent frames, judge from the newest one and call report_screen exactly once. Use outcome=succeeded only when the newest frame visibly shows the intended effect; if nothing visibly changed use failed or unclear. Ignore the Nimbus window (the agent's own panel) and never report its text.\nIf you cannot call the function, reply with exactly one line: state=<ready|loading|animating|popup|error|unclear>; outcome=<succeeded|failed|pending|unclear>; note=<at most 30 words>\nTask: {task}\nVERIFY the last actions: {actions}")
}

#[derive(Clone)]
pub struct Verdict {
    pub state: String,
    pub outcome: String,
    pub note: String,
    /// 翻译官建议执行官接下来操作的控件文字（仅提示，可为空）
    pub next: String,
    pub latency: u64,
}

pub fn verdict(a: &Answer) -> Option<Verdict> {
    if let Some((_, _, v)) = a.calls.iter().find(|c| c.1 == "report_screen") {
        let s = |k: &str| v[k].as_str().unwrap_or("unclear").to_string();
        return Some(Verdict { state: s("state"), outcome: s("outcome"), note: v["note"].as_str().unwrap_or("").into(), next: nimbus_core::text::cut(v["next"].as_str().unwrap_or(""), 80), latency: a.latency });
    }
    let field = |k: &str| a.text.split(';').find_map(|p| p.trim().strip_prefix(k)?.strip_prefix('=').map(|v| v.trim().to_string()));
    Some(Verdict { state: field("state")?, outcome: field("outcome")?, note: field("note").unwrap_or_default(), next: field("next").unwrap_or_default(), latency: a.latency })
}

pub fn action_tools() -> Vec<Value> {
    let int = json!({ "type": "integer" });
    let s = json!({ "type": "string" });
    let xy = json!({ "type": "number", "description": "Normalized 0-1000 screen coordinate" });
    let sensitive = json!({ "type": "boolean", "description": "true if it sends, pays, deletes, submits or is irreversible" });
    vec![
        function("click", "Click a point on screen.", json!({ "x": xy, "y": xy, "target": s, "count": int, "button": { "type": "string", "enum": ["left", "right"] }, "sensitive": sensitive }), &["x", "y", "target"]),
        function("type_text", "Type text into the focused field, exactly as given.", json!({ "text": s, "press_enter": { "type": "boolean" }, "sensitive": sensitive }), &["text"]),
        function("press_keys", "Press key combos in order, e.g. [\"ctrl+l\"].", json!({ "keys": { "type": "array", "items": s }, "sensitive": sensitive }), &["keys"]),
        function("scroll", "Scroll at a point.", json!({ "direction": { "type": "string", "enum": ["up", "down", "left", "right"] }, "amount": int, "x": xy, "y": xy }), &["direction"]),
        function("wait", "Wait for the UI.", json!({ "ms": int }), &["ms"]),
        function("finish", "Call when the goal is reached or cannot be reached.", json!({ "success": { "type": "boolean" }, "note": s }), &["success", "note"]),
    ]
}

// ── 语音转写 ──
pub fn transcribe(url: &str, key: &str, pcm: &[u8]) -> R<String> {
    let s = Socket::connect(url, key)?;
    s.send(&session_update("Transcribe the user's speech.", &[], 400, json!({ "model": "qwen3-asr-flash-realtime" })))?;
    expect(&s, "session.updated", Duration::from_secs(8))?;
    for chunk in pcm.chunks(32_000) {
        s.send(&json!({ "type": "input_audio_buffer.append", "audio": B64.encode(chunk) }).to_string())?;
    }
    s.send(r#"{"type":"input_audio_buffer.commit"}"#)?;
    let end = Instant::now() + Duration::from_secs(30);
    while Instant::now() < end {
        let Some(v) = event(&s, Duration::from_millis(200))? else { continue };
        match v["type"].as_str().unwrap_or("") {
            "conversation.item.input_audio_transcription.completed" => return Ok(v["transcript"].as_str().unwrap_or("").trim().into()),
            "conversation.item.input_audio_transcription.failed" | "error" => return Err(error_text(&v)),
            _ => {}
        }
    }
    Err("Voice transcription timed out".into())
}
