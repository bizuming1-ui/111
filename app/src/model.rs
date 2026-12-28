//! MOSS-Live-1.1 会话层：一个任务一条实时连接，任务结束立即 `session.close` 停止计费。
//! `turn`（带工具，参数一到就执行）与 `complete`（复核、子任务用的旁路小会话）。
//! 协议在 `nimbus_core::moss`（浏览器模拟器编译的是同一份），这里只接网络与线程。
use crate::config::Config;
use crate::net::{self, Socket, WsError};
use crate::win::R;
use nimbus_core::moss::{self, Ev, History, MAX_CALLS, Parser, Profile, Round};
pub use nimbus_core::moss::{Reply, Sink};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Status {
    pub state: &'static str,
    pub requests: u64,
    pub ttft_ms: u64,
    pub elapsed_ms: u64,
    pub upload_kb: u64,
    /// 本次程序运行累计的计费毫秒（从 session_attached 到 session.close）
    pub billed_ms: u64,
    pub error: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status { state: "off", ..Default::default() }));
/// 预先握手好的连接（未 attach_session，不计费）
static WARM: Mutex<Option<(u64, Conn)>> = Mutex::new(None);
static SERIAL: AtomicU64 = AtomicU64::new(1);
static WARMING: AtomicBool = AtomicBool::new(false);
/// 正在后台挂断的会话数；退出前要等它清零
static CLOSING: AtomicU64 = AtomicU64::new(0);
/// 服务端接受过的会话配置形状（对应的工具表指纹, 形状）。同时存盘，下次启动一次通过。
static PROFILE: Mutex<Option<(u64, Profile)>> = Mutex::new(None);

pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_status(f: impl FnOnce(&mut Status)) {
    f(&mut STATUS.lock().unwrap_or_else(|e| e.into_inner()));
}

/// 退出前把挂断发完，避免会话挂在服务端继续计费。
pub fn flush() {
    let until = Instant::now() + Duration::from_secs(6);
    while CLOSING.load(Ordering::SeqCst) > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// 候选实时地址：设置里填了就只用它，否则两个官方域名一起实测。
pub fn endpoints(c: &Config) -> Vec<String> {
    let custom = c.string("apiUrl", "");
    if custom.is_empty() { moss::HOSTS.iter().map(|h| moss::url(h)).collect() } else { vec![moss::url(&custom)] }
}

struct Conn {
    socket: Arc<Socket>,
    events: Receiver<Ev>,
    alive: Arc<AtomicBool>,
    /// 本会话是否从回复文字里提取动作
    text_tools: Arc<AtomicBool>,
}

impl Conn {
    fn open(c: &Config, key: usize) -> R<Conn> {
        let keys = c.api_keys();
        if keys.is_empty() {
            return Err("Enter your MOSS API Key in Settings".into());
        }
        let urls = endpoints(c);
        let mode = c.string("route", "auto");
        let mut index = key;
        loop {
            let headers = format!("Authorization: Bearer {}\r\n", keys[index % keys.len()]);
            let probes: Vec<String> = urls.iter().map(|u| moss::probe_url(u)).collect();
            let chosen = net::choose(&probes, &headers, &mode);
            match Socket::open(&urls[chosen], &headers) {
                Ok(socket) => return Ok(Conn::start(Arc::new(socket))),
                // 鉴权、额度、限流：换下一把备用 Key
                Err(WsError::Refused(s)) if matches!(s, 401 | 402 | 403 | 429) && index + 1 < keys.len() => index += 1,
                Err(WsError::Refused(s)) => return Err(explain(s)),
                Err(WsError::Network(e)) => return Err(e),
            }
        }
    }

    /// 读线程：解析事件，语音收到即确认，动作执行期间网络照常接收。
    fn start(socket: Arc<Socket>) -> Conn {
        let (tx, events) = channel();
        let alive = Arc::new(AtomicBool::new(true));
        let (reader, flag) = (socket.clone(), alive.clone());
        let text_tools = Arc::new(AtomicBool::new(false));
        let typed = text_tools.clone();
        std::thread::spawn(move || {
            let mut parser = Parser::default();
            let mut buf = vec![0u8; 65536];
            while let Some(text) = reader.receive(&mut buf) {
                parser.text_tools = typed.load(Ordering::SeqCst);
                for ev in parser.parse(&text) {
                    if let Some(ack) = parser.ack(&ev) {
                        let _ = reader.send(&ack.to_string());
                    }
                    if tx.send(ev).is_err() {
                        return;
                    }
                }
            }
            flag.store(false, Ordering::SeqCst);
        });
        Conn { socket, events, alive, text_tools }
    }

    fn send(&self, v: &Value) -> R<()> {
        let text = v.to_string();
        set_status(|s| s.upload_kb = text.len() as u64 / 1024);
        self.socket.send(&text)
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        self.socket.close();
    }
}

fn explain(status: u32) -> String {
    let hint = match status {
        401 => "MOSS API Key rejected (create one at platform.moss.cn)",
        402 => "MOSS balance exhausted: top up, then retry",
        403 => "Access denied by MOSS (check the key; a proxy exit outside China can also cause this)",
        404 => "Endpoint not found (check the endpoint setting)",
        429 => "Rate limited: MOSS-Live allows 3 concurrent sessions per account",
        _ => "MOSS connection failed",
    };
    format!("{hint} (HTTP {status})")
}

/// 用户开始打字时就完成 DNS / TCP / TLS / WebSocket 握手；不发 `attach_session`，所以不计费。
/// 60 秒内没有任务就关掉。
pub fn preconnect(c: &Config) {
    if c.api_keys().is_empty() || WARM.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|w| w.1.alive.load(Ordering::SeqCst)) || WARMING.swap(true, Ordering::SeqCst) {
        return;
    }
    let c = c.clone();
    std::thread::spawn(move || {
        let id = SERIAL.fetch_add(1, Ordering::SeqCst);
        match Conn::open(&c, 0) {
            Ok(conn) => *WARM.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, conn)),
            Err(e) => set_status(|s| s.error = e),
        }
        WARMING.store(false, Ordering::SeqCst);
        std::thread::sleep(Duration::from_secs(60));
        let mut warm = WARM.lock().unwrap_or_else(|e| e.into_inner());
        if warm.as_ref().is_some_and(|w| w.0 == id) {
            *warm = None;
        }
    });
}

/// 取预热连接（或新建）并 `attach_session`。从 `session_attached` 起计费。
fn attach(c: &Config, key: usize) -> R<(Conn, Instant)> {
    let mut warm = WARM.lock().unwrap_or_else(|e| e.into_inner()).take().map(|w| w.1).filter(|w| w.alive.load(Ordering::SeqCst));
    loop {
        let reused = warm.is_some();
        let conn = match warm.take() {
            Some(conn) => conn,
            None => Conn::open(c, key)?,
        };
        if conn.send(&moss::attach()).is_ok() {
            let until = Instant::now() + Duration::from_secs(8);
            while let Ok(ev) = conn.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                match ev {
                    Ev::Attached(_) => return Ok((conn, Instant::now())),
                    Ev::Error { code, message } => return Err(format!("MOSS refused the session: {code} {message}")),
                    _ => {}
                }
            }
        }
        // 预热连接可能已被服务端回收：新建一条再试一次
        if !reused {
            return Err("MOSS did not attach a session within 8 s".into());
        }
    }
}

/// 一个任务（或一次旁路提问）的实时会话。丢弃即挂断。
#[derive(Default)]
pub struct Live {
    conn: Option<Conn>,
    since: Option<Instant>,
    opening: Option<JoinHandle<R<(Conn, Instant)>>>,
    history: History,
    configured: bool,
    billed_ms: u64,
}

impl Live {
    /// 任务一开始就并行建会话，与截屏同时进行。
    pub fn start(&mut self, c: &Config) {
        if self.conn.is_none() && self.opening.is_none() {
            let c = c.clone();
            self.opening = Some(std::thread::spawn(move || attach(&c, 0)));
        }
    }

    fn ensure(&mut self, c: &Config) -> R<()> {
        if self.conn.as_ref().is_some_and(|x| !x.alive.load(Ordering::SeqCst)) {
            self.close();
        }
        if self.conn.is_none() {
            let (conn, at) = match self.opening.take() {
                Some(h) => h.join().unwrap_or_else(|_| Err("connection thread failed".into()))?,
                None => attach(c, 0)?,
            };
            (self.conn, self.since) = (Some(conn), Some(at));
            (self.history, self.configured) = (History::default(), false);
        }
        Ok(())
    }

    pub fn billed_ms(&self) -> u64 {
        self.billed_ms + self.since.map_or(0, |s| s.elapsed().as_millis() as u64)
    }

    /// 立即挂断（停止计费）。回执在后台等待，不耽误界面。下次 `turn` 会新建会话并重放历史。
    pub fn close(&mut self) {
        if let Some(h) = self.opening.take()
            && let Ok(Ok((conn, at))) = h.join()
        {
            (self.conn, self.since) = (Some(conn), Some(at));
        }
        let Some(conn) = self.conn.take() else { return };
        let ms = self.since.take().map_or(0, |s| s.elapsed().as_millis() as u64);
        self.billed_ms += ms;
        set_status(|s| (s.billed_ms, s.state) = (s.billed_ms + ms, "off"));
        CLOSING.fetch_add(1, Ordering::SeqCst);
        let sent = conn.send(&moss::close()).is_ok();
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(5);
            while sent && let Ok(ev) = conn.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                if matches!(ev, Ev::Closed(_)) {
                    break;
                }
            }
            drop(conn);
            CLOSING.fetch_sub(1, Ordering::SeqCst);
        });
    }

    /// 一轮决策。`messages` 为完整对话（首条 system）；工具调用参数一到就交给 `sink` 执行。
    pub fn turn(&mut self, c: &Config, messages: &[Value], tools: &[Value], careful: bool, sink: &mut dyn Sink) -> R<Reply> {
        let timeout = Duration::from_secs(c.int("turnTimeoutSec", 45).clamp(10, 180) as u64);
        let mut retried = false;
        loop {
            let mut reply = Reply::default();
            match self.attempt(c, messages, tools, careful, timeout, sink, &mut reply) {
                Ok(()) => {
                    reply.billed_ms = self.billed_ms();
                    set_status(|s| (s.state, s.elapsed_ms) = ("ready", reply.elapsed));
                    return Ok(reply);
                }
                Err(e) => {
                    self.close();
                    // 已经收到内容后绝不重发（动作可能已执行）
                    if !retried && reply.calls.is_empty() && reply.content.is_empty() && !sink.stop() && !e.contains("MOSS refused") && !e.contains("API Key") {
                        retried = true;
                        continue;
                    }
                    if !reply.calls.is_empty() {
                        return Ok(reply);
                    }
                    set_status(|s| (s.state, s.error) = ("off", e.clone()));
                    return Err(e);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn attempt(&mut self, c: &Config, messages: &[Value], tools: &[Value], careful: bool, timeout: Duration, sink: &mut dyn Sink, reply: &mut Reply) -> R<()> {
        self.ensure(c)?;
        let Some(conn) = &self.conn else { return Err("not connected".into()) };
        if !self.configured {
            let system = messages.first().filter(|m| m["role"] == "system").and_then(|m| m["content"].as_str()).unwrap_or("Answer the request.");
            configure(conn, system, &moss::tools(tools, c.flag("batch")))?;
            self.configured = true;
        }
        let batch = self.history.sync(messages, careful);
        for ev in &batch.events {
            conn.send(ev)?;
        }
        let event_id = format!("r{}", SERIAL.fetch_add(1, Ordering::SeqCst));
        if !batch.call_ids.is_empty() {
            // 协议要求：工具结果写入确认后才能 response.create
            let mut waiting = batch.call_ids.clone();
            let until = Instant::now() + Duration::from_secs(5);
            while !waiting.is_empty() {
                match conn.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(Ev::Written(id)) => waiting.retain(|w| w != &id),
                    Ok(Ev::Error { code, message }) if fatal(&code) => return Err(format!("{code}: {message}")),
                    Ok(_) => {}
                    Err(_) => return Err("MOSS did not confirm the tool results".into()),
                }
            }
            conn.send(&moss::respond_calls(&batch.call_ids, &event_id))?;
        } else {
            let ask = if tools.is_empty() { "Reply now with the requested result only." } else { "Act now on the latest task and screenshot by calling tools. Call task_done only when the result is visible." };
            conn.send(&moss::respond(ask, &event_id))?;
        }
        let clock = Instant::now();
        set_status(|s| {
            (s.state, s.error) = ("requesting", String::new());
            s.requests += 1;
        });
        let mut round = Round::new(&event_id);
        let mut last = Instant::now();
        let first = |reply: &mut Reply| {
            if reply.ttft == 0 {
                reply.ttft = clock.elapsed().as_millis().max(1) as u64;
                set_status(|s| (s.state, s.ttft_ms) = ("streaming", reply.ttft));
            }
        };
        loop {
            if sink.stop() {
                let _ = conn.send(&json!({ "action": "response.cancel" }));
                reply.finish = "interrupted".into();
                break;
            }
            match conn.events.recv_timeout(Duration::from_millis(5)) {
                Ok(ev) => {
                    round.feed(&ev);
                    match ev {
                        Ev::Text(t) => {
                            first(reply);
                            reply.content.push_str(&t);
                            sink.delta("text", &t);
                        }
                        Ev::Audio { .. } => first(reply),
                        Ev::Call { call_id, name, arguments } => {
                            first(reply);
                            self.history.issued(&call_id);
                            for call in moss::local_calls(&call_id, &name, &arguments) {
                                if reply.calls.len() < MAX_CALLS && !reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
                                    if reply.first_action == 0 {
                                        reply.first_action = clock.elapsed().as_millis().max(1) as u64;
                                    }
                                    reply.calls.push(call.clone());
                                    sink.tool(&call);
                                }
                            }
                        }
                        Ev::Configured(Some(e)) => return Err(format!("MOSS refused the session settings: {e}")),
                        Ev::Error { code, message } if fatal(&code) => {
                            let hint = if code.contains("item") { " (the server rejected the screenshot or a history item)" } else { "" };
                            return Err(format!("MOSS refused the request: {code} {message}{hint}"));
                        }
                        Ev::Closed(_) => return Err("MOSS closed the session".into()),
                        _ => {}
                    }
                    // 动作在回调里执行：执行耗时不算模型沉默
                    last = Instant::now();
                }
                Err(RecvTimeoutError::Timeout) => {
                    if last.elapsed() > timeout || clock.elapsed() > timeout * 4 {
                        return Err(format!("The model gave no answer within {} s", timeout.as_secs()));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Err("Network error: the realtime connection dropped".into()),
            }
            if round.finished(last.elapsed().as_millis() as u64) {
                break;
            }
        }
        reply.elapsed = clock.elapsed().as_millis() as u64;
        reply.route = moss::MODEL.into();
        if reply.finish.is_empty() {
            reply.finish = if reply.calls.is_empty() { "stop".into() } else { "tool_calls".into() };
        }
        if !reply.calls.is_empty() || !reply.content.is_empty() {
            self.history.replied();
        }
        Ok(())
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.close();
    }
}

fn fingerprint(tools: &[Value]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    env!("CARGO_PKG_VERSION").hash(&mut h);
    tools.iter().for_each(|t| t.to_string().hash(&mut h));
    h.finish()
}

fn profile_path() -> std::path::PathBuf {
    crate::config::home().join("session_profile.json")
}

/// 上次被接受的形状；工具表或版本变了就从完整配置重新开始。
fn remembered(key: u64) -> Profile {
    let mut cached = PROFILE.lock().unwrap_or_else(|e| e.into_inner());
    if cached.is_none() {
        *cached = std::fs::read_to_string(profile_path()).ok().and_then(|t| {
            let v: Value = serde_json::from_str(&t).ok()?;
            Some((v["key"].as_u64()?, serde_json::from_value(v["profile"].clone()).ok()?))
        });
    }
    match &*cached {
        Some((k, p)) if *k == key => p.clone(),
        // 旁路会话（无工具）沿用指令与人设的形状
        Some((_, p)) => Profile { tools: Default::default(), ..p.clone() },
        None => Profile::default(),
    }
}

/// 建会话后的配置：逐条发送并等回执；被拒时由 `moss::configure` 定位、改名或降级重试。
fn configure(conn: &Conn, system: &str, tools: &[Value]) -> R<()> {
    for event in moss::media() {
        conn.send(&event)?;
    }
    let key = fingerprint(tools);
    let mut profile = remembered(key);
    let before = profile.clone();
    let outcome = moss::configure(system, tools, &mut profile, |session| {
        conn.send(&json!({ "action": "session.update", "session": session }))?;
        // 按接口文档：等配置确认后再继续
        let mut until = Instant::now() + Duration::from_secs(5);
        let mut error = None;
        loop {
            match conn.events.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Ev::Configured(result)) => return Ok(result),
                // 有的拒绝以 `error` 事件返回；媒体设置出错也走这里，所以再等一会儿配置回执
                Ok(Ev::Error { code, message }) if fatal(&code) => {
                    error = Some(format!("{code} {message}"));
                    until = until.min(Instant::now() + Duration::from_secs(1));
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) if error.is_some() => return Ok(error),
                Err(RecvTimeoutError::Timeout) => return Err("MOSS did not confirm the session settings".to_string()),
                Err(RecvTimeoutError::Disconnected) => return Err(error.map_or("Network error: the realtime connection dropped".into(), |e| format!("MOSS refused the session settings: {e}"))),
            }
        }
    })?;
    match outcome {
        Ok(notes) => {
            conn.text_tools.store(profile.text_tools() && !tools.is_empty(), Ordering::SeqCst);
            if !notes.is_empty() {
                note_session(&format!("{}\naccepted: {}", notes.join("\n"), profile.summary(tools)));
            }
            // 只有带工具的主会话决定要记住的形状
            if !tools.is_empty() {
                if profile != before {
                    let _ = std::fs::write(profile_path(), json!({ "key": key, "profile": profile }).to_string());
                }
                *PROFILE.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, profile));
            }
            Ok(())
        }
        Err(r) => {
            note_session(&format!("failed at {}: {}", r.field, r.reason));
            Err(format!("MOSS refused the session settings: {} (field: {}; see %APPDATA%\\Nimbus\\session.log)", r.reason, r.field))
        }
    }
}

/// 协商记录：只写字段名与服务端的原因，不含指令内容和 Key。
fn note_session(text: &str) {
    use std::io::Write;
    let path = crate::config::home().join("session.log");
    let fresh = std::fs::metadata(&path).is_ok_and(|m| m.len() > 64 * 1024);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).write(true).append(!fresh).truncate(fresh).open(path) {
        let _ = writeln!(f, "[{}]\n{text}", crate::win::local_time("iso"));
    }
}

/// 可忽略的控制类错误之外都算失败。
fn fatal(code: &str) -> bool {
    !matches!(code, "unsupported_control" | "unknown_response" | "unknown_item" | "unknown_call_id")
}

struct Quiet<'a>(&'a dyn Fn() -> bool);
impl Sink for Quiet<'_> {
    fn delta(&mut self, _: &str, _: &str) {}
    fn tool(&mut self, _: &Value) {}
    fn stop(&self) -> bool {
        (self.0)()
    }
}

/// `nimbus probe`：用正式任务同一条路径验证会话配置与工具调用（不截屏、不执行动作，按实际连接时长计费几秒）。
pub fn probe(c: &Config) -> R<String> {
    let screen = crate::win::screen();
    let system = nimbus_core::prompt::system(&nimbus_core::prompt::Screen { w: screen.w, h: screen.h, batch: c.flag("batch"), smart_wait: c.flag("smartWait") }, "");
    let messages = [json!({ "role": "system", "content": system }), json!({ "role": "user", "content": "Connection check, no screen action: call task_done now with summary \"ok\" and success true." })];
    let clock = Instant::now();
    let halted = || clock.elapsed() > Duration::from_secs(60);
    let mut sink = Quiet(&halted);
    let tools = nimbus_core::prompt::schema(c.flag("subagents"));
    let reply = Live::default().turn(c, &messages, &tools, false, &mut sink)?;
    let registered = moss::tools(&tools, c.flag("batch"));
    let profile = remembered(fingerprint(&registered));
    let called: Vec<&str> = reply.calls.iter().filter_map(|x| x["function"]["name"].as_str()).collect();
    if !called.contains(&"task_done") {
        return Err(format!("session settings accepted, but the model did not call the tool (said: {})", reply.content.trim()));
    }
    Ok(format!("OK MOSS session accepted ({}); tool call works; first response {} ms", profile.summary(&registered), reply.ttft))
}

/// 单次无工具提问（子任务、点击定位复核、看图回答是否）：独立短会话，答完立即挂断。
pub fn complete(c: &Config, messages: Vec<Value>, stop: &dyn Fn() -> bool, timeout: Duration) -> R<String> {
    let clock = Instant::now();
    let halted = || stop() || clock.elapsed() > timeout;
    let mut sink = Quiet(&halted);
    let reply = Live::default().turn(c, &messages, &[], false, &mut sink)?;
    if reply.content.trim().is_empty() {
        return Err(if stop() { "stopped by user".into() } else { "timed out".into() });
    }
    Ok(reply.content)
}
