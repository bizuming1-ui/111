//! 百炼 / 自建兼容接口：请求体、SSE、多路由对冲、故障切换、缓存标记。
use crate::config::Config;
use crate::net;
use crate::win::R;
use nimbus_core::race::{self, Level, Policy, Transport};
pub use nimbus_core::race::{Reply, Sink};
use nimbus_core::sse::{Ev, Sse};
use nimbus_core::stream::{self, strip_cache_marks};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct Route {
    pub url: String,
    pub key: String,
    pub model: String,
    pub engine: String,
    pub backup: bool,
}

impl Route {
    fn id(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.key.hash(&mut h);
        format!("{}|{}|{:x}", self.url, self.model, h.finish())
    }
    pub fn label(&self) -> String {
        let host = net::parse_url(&self.url).map(|u| u.host).unwrap_or_else(|_| "endpoint".into());
        let short = match host.split_once('.') {
            Some((_, rest)) if rest.contains(".maas.") => rest.to_string(),
            _ => host,
        };
        format!("{}@{short}", self.model)
    }
}

#[derive(Default, Clone, Copy)]
struct Stat {
    ttft: f64,
    cooldown: Option<Instant>,
    samples: u32,
}

static ROUTER: LazyLock<Mutex<HashMap<String, Stat>>> = LazyLock::new(Default::default);

fn stat(id: &str) -> Stat {
    ROUTER.lock().unwrap().get(id).copied().unwrap_or_default()
}

fn note_success(id: &str, ttft: f64) {
    let mut m = ROUTER.lock().unwrap();
    let s = m.entry(id.into()).or_default();
    s.ttft = if s.samples == 0 { ttft } else { s.ttft * 0.6 + ttft * 0.4 };
    s.samples += 1;
    s.cooldown = None;
}

fn note_failure(id: &str, status: u32) {
    let secs = match status {
        401 | 403 => 600,
        429 => 30,
        _ => 10,
    };
    ROUTER.lock().unwrap().entry(id.into()).or_default().cooldown = Some(Instant::now() + Duration::from_secs(secs));
}

fn score(r: &Route) -> f64 {
    let s = stat(&r.id());
    if s.cooldown.is_some_and(|c| c > Instant::now()) {
        return 1e12;
    }
    if s.samples == 0 { if r.backup { 1e9 } else { 0.0 } } else { s.ttft }
}

pub fn routes(c: &Config) -> R<Vec<Route>> {
    let base = c.model_base()?;
    let engine = c.engine_of(&c.base_url(), &c.model());
    let resolve = |root: &str, model: &str| -> R<String> {
        if crate::config::is_realtime(model) { crate::omni::realtime_url(root, model, &c.workspace()) } else { Ok(format!("{root}/chat/completions")) }
    };
    let primary = resolve(&base, &c.model())?;
    let mut keys = c.api_keys();
    // 百炼 Key（含环境变量里的）绝不发给自建服务
    if engine == "local" {
        keys = vec![if c.key_source == "saved" && !c.api_key.is_empty() { c.api_key.clone() } else { "EMPTY".into() }];
    }
    if keys.is_empty() {
        keys.push(String::new());
    }
    let mut list: Vec<Route> = keys.into_iter().map(|key| Route { url: primary.clone(), key, model: c.model(), engine: engine.clone(), backup: false }).collect();
    for r in &c.routes {
        let base = r.base_url.trim().trim_end_matches('/').trim_end_matches("/chat/completions").replace("{workspaceId}", &c.workspace());
        let model = if r.model.is_empty() { c.model() } else { r.model.clone() };
        let Ok(url) = resolve(&base, &model) else { continue };
        let engine = c.engine_of(&base, &model);
        list.push(Route { url, key: r.key.clone(), model, engine, backup: true });
    }
    let mut scored: Vec<(f64, usize, Route)> = list.into_iter().enumerate().map(|(i, r)| (score(&r), i, r)).collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    Ok(scored.into_iter().map(|x| x.2).collect())
}

/// 任务开始时先把 TLS/HTTP2 连接建好（第一次观察的同时进行），第一步请求不再等握手。
/// 只发一个空 GET（接口回 4xx，不计费），失败直接忽略。
pub fn preconnect(c: &Config) {
    let Some(route) = routes(c).ok().and_then(|r| r.into_iter().find(|r| r.url.starts_with("http"))) else { return };
    std::thread::spawn(move || {
        let headers = format!("Authorization: Bearer {}\r\n", route.key);
        if let Ok(r) = net::request("GET", &route.url, &headers, &[], 5_000, Default::default()) {
            let _ = r.body(4_096);
        }
    });
}

pub fn mark_cache(m: &mut Value) {
    let ephemeral = json!({ "type": "ephemeral" });
    if let Some(s) = m["content"].as_str() {
        if !s.is_empty() {
            m["content"] = json!([{ "type": "text", "text": s, "cache_control": ephemeral }]);
        }
    } else if let Some(last) = m["content"].as_array_mut().and_then(|a| a.last_mut()) {
        last["cache_control"] = ephemeral;
    }
}

pub fn request_body(c: &Config, route: &Route, messages: &[Value], tools: &[Value], max_tokens: u32) -> Vec<u8> {
    let local = route.engine == "local";
    let effort = c.effort();
    let mut messages = messages.to_vec();
    if local {
        strip_cache_marks(&mut messages);
    }
    let mut body = json!({ "model": route.model, "messages": messages, "stream": true, "stream_options": { "include_usage": true }, "max_tokens": max_tokens });
    let thinking = effort != "none";
    let level = match effort.as_str() {
        "high" => if c.is_qwen4(&route.model) { "high" } else { "medium" },
        "max" => "xhigh",
        _ => "low",
    };
    if !thinking {
        body["temperature"] = json!(0.2);
    }
    if local {
        let mut t = json!({ "enable_thinking": thinking });
        if thinking {
            t["reasoning_effort"] = json!(level);
            t["preserve_thinking"] = json!(true);
        }
        body["chat_template_kwargs"] = t;
    } else {
        body["enable_thinking"] = json!(thinking);
        body["vl_high_resolution_images"] = json!(true);
        if thinking {
            body["reasoning_effort"] = json!(level);
            body["preserve_thinking"] = json!(true);
        }
    }
    if !tools.is_empty() {
        body["tools"] = json!(tools);
        body["tool_choice"] = json!("auto");
        body["parallel_tool_calls"] = json!(true);
    }
    serde_json::to_vec(&body).unwrap_or_default()
}

fn lane(route: Route, body: Arc<Vec<u8>>, tx: Sender<(usize, Ev)>, id: usize, slot: Arc<net::Handle>, stall_ms: i32) {
    std::thread::spawn(move || {
        let send = |e: Ev| tx.send((id, e)).is_ok();
        if route.url.starts_with("ws") {
            crate::omni::realtime_turn(&route, &body, &slot, &mut |e| send(e));
            return;
        }
        let headers = format!("Authorization: Bearer {}\r\nContent-Type: application/json\r\nAccept: text/event-stream\r\n", route.key);
        let response = match net::request("POST", &route.url, &headers, &body, stall_ms, slot) {
            Ok(r) => r,
            Err(e) => {
                send(Ev::Error(0, e));
                return;
            }
        };
        if response.status >= 300 {
            let raw = response.body(20_000).unwrap_or_default();
            let v: Value = serde_json::from_slice(&raw).unwrap_or_default();
            let msg = v["error"]["message"].as_str().or(v["message"].as_str()).map(String::from).unwrap_or_else(|| nimbus_core::text::cut(&String::from_utf8_lossy(&raw), 500));
            send(Ev::Error(response.status, msg));
            return;
        }
        let mut sse = Sse::new(crate::now_ms());
        let mut pending = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let n = match response.read(&mut buf) {
                Ok(n) => n,
                Err(e) => {
                    send(Ev::Error(0, e));
                    return;
                }
            };
            if n == 0 {
                break;
            }
            pending.extend_from_slice(&buf[..n]);
            while let Some(i) = pending.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = pending.drain(..=i).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(data) = line.trim().strip_prefix("data:") else { continue };
                for e in sse.feed(data.trim()) {
                    let done = matches!(e, Ev::Done(_) | Ev::Error(..));
                    if !send(e) || done {
                        return;
                    }
                }
            }
        }
        for e in sse.close() {
            send(e);
        }
    });
}

struct WinNet<'a> {
    c: &'a Config,
    routes: &'a [Route],
    tools: &'a [Value],
    stall_ms: i32,
    clock: Instant,
    tx: Sender<(usize, Ev)>,
    rx: Receiver<(usize, Ev)>,
    slots: Vec<Arc<net::Handle>>,
    /// 同一路由、同一档位的请求体只序列化一次（对冲时不再重复处理几 MB 的截图）
    bodies: HashMap<(usize, Level), Arc<Vec<u8>>>,
}

impl WinNet<'_> {
    fn body(&self, route: &Route, level: Level, messages: &[Value]) -> Vec<u8> {
        let mut c = self.c.clone();
        let mut messages = std::borrow::Cow::Borrowed(messages);
        if level != Level::Full {
            stream::strip_video(messages.to_mut());
        }
        if level == Level::Light && c.effort() != "none" {
            c.set("effort", json!("low"));
        }
        if route.url.starts_with("ws") { crate::omni::realtime_body(&c, &messages, self.tools) } else { request_body(&c, route, &messages, self.tools, 32768) }
    }
}

impl Transport for WinNet<'_> {
    fn now_ms(&mut self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }
    fn open(&mut self, lane_id: usize, route: usize, level: Level, fresh: bool, messages: &[Value]) {
        if fresh {
            net::rotate();
        }
        let r = self.routes[route].clone();
        // 消息只在服务端以 400 拒绝（缓存标记 / 视频）时被改写，那时缓存已在 failed() 里清空
        let body = match self.bodies.get(&(route, level)) {
            Some(b) => b.clone(),
            None => {
                let b = Arc::new(self.body(&r, level, messages));
                self.bodies.insert((route, level), b.clone());
                b
            }
        };
        let slot = Arc::new(net::Handle::default());
        lane(r, body, self.tx.clone(), lane_id, slot.clone(), self.stall_ms);
        self.slots.push(slot);
    }
    fn close(&mut self, lane_id: usize) {
        if let Some(h) = self.slots.get(lane_id) {
            h.close();
        }
    }
    fn recv(&mut self, wait_ms: u64) -> Option<(usize, Ev)> {
        self.rx.recv_timeout(Duration::from_millis(wait_ms)).ok()
    }
    fn sleep(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
    fn typical_ttft(&mut self, route: usize) -> f64 {
        stat(&self.routes[route].id()).ttft
    }
    fn succeeded(&mut self, route: usize, ttft_ms: u64) {
        note_success(&self.routes[route].id(), ttft_ms as f64);
    }
    fn failed(&mut self, route: usize, status: u32) {
        // 请求体可能即将被改写（去缓存标记 / 去视频），下一次重新序列化
        if status == 400 {
            self.bodies.clear();
        }
        note_failure(&self.routes[route].id(), status);
    }
}

/// 一轮模型调用。调度逻辑在 `nimbus_core::race`（模拟器编译的是同一份），这里只接网络。
pub fn turn(c: &Config, messages: &mut Vec<Value>, tools: &[Value], sink: &mut dyn Sink) -> R<Reply> {
    let routes = routes(c)?;
    let ids: Vec<String> = routes.iter().map(Route::id).collect();
    let labels: Vec<String> = routes.iter().map(Route::label).collect();
    let mut race = c.int("race", 2).clamp(1, 4) as usize;
    if routes[0].url.starts_with("ws") && ids.iter().collect::<std::collections::HashSet<_>>().len() < 2 {
        race = 1;
    }
    let stall_ms = c.int("stallMs", 45_000).max(5_000) as i32;
    let rescue = c.int("rescueMs", 15_000);
    let policy = Policy {
        race,
        hedge_ms: c.int("hedgeMs", 800).max(0) as u64,
        adaptive: c.string("duplicateHedge", "adaptive") != "immediate",
        stall_ms: stall_ms as u64,
        rescue_ms: if rescue <= 0 { 0 } else { rescue.max(5_000) as u64 },
    };
    let (tx, rx) = channel();
    let mut net = WinNet { c, routes: &routes, tools, stall_ms, clock: Instant::now(), tx, rx, slots: vec![], bodies: Default::default() };
    race::run(&mut net, policy, &ids, &labels, messages, sink)
}

/// 单次无工具文本请求（子 Agent、精确定位复核用）。
pub fn complete(c: &Config, messages: Vec<Value>, max_tokens: u32, stop: &dyn Fn() -> bool, timeout: Duration) -> R<(String, [u64; 5])> {
    let route = routes(c)?.into_iter().find(|r| !r.url.starts_with("ws")).ok_or("Sub-agents need an HTTP model; do the work yourself")?;
    let mut quick = c.clone();
    quick.set("effort", json!("none"));
    let body = Arc::new(request_body(&quick, &route, &messages, &[], max_tokens));
    let (tx, rx) = channel();
    let slot = Arc::new(net::Handle::default());
    lane(route, body, tx, 0, slot.clone(), timeout.as_millis() as i32);
    let (mut text, mut usage) = (String::new(), [0; 5]);
    let clock = Instant::now();
    loop {
        if stop() || clock.elapsed() > timeout {
            slot.close();
            return Err(if stop() { "stopped by user".into() } else { "timed out".into() });
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok((_, Ev::Text(t))) => text.push_str(&t),
            Ok((_, Ev::Usage(u))) => usage = u,
            Ok((_, Ev::Done(f))) => {
                if f == "length" {
                    text.push_str(" …(truncated)");
                }
                return Ok((text, usage));
            }
            Ok((_, Ev::Error(s, m))) => return Err(format!("HTTP {s} {m}")),
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err("connection lost".into()),
        }
    }
}

/// 保活：GET /models 不产生 Token。
pub fn warm(c: &Config) {
    let Ok(routes) = routes(c) else { return };
    for r in routes.into_iter().filter(|r| !r.key.is_empty() && !r.url.starts_with("ws")) {
        std::thread::spawn(move || {
            let url = r.url.replace("/chat/completions", "/models");
            let headers = format!("Authorization: Bearer {}\r\n", r.key);
            if let Ok(resp) = net::request("GET", &url, &headers, &[], 10_000, Default::default()) {
                let _ = resp.body(200_000);
            }
        });
    }
}
