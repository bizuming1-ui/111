//! 百炼 / 自建兼容接口：请求体、SSE、多路由对冲、故障切换、缓存标记。
use crate::config::Config;
use crate::net;
use crate::win::R;
use nimbus_core::stream;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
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

pub fn strip_cache_marks(messages: &mut [Value]) -> bool {
    let mut removed = false;
    for m in messages {
        let Some(parts) = m.get_mut("content").and_then(Value::as_array_mut) else { continue };
        let mut hit = false;
        for p in parts.iter_mut() {
            if let Some(o) = p.as_object_mut() {
                hit |= o.remove("cache_control").is_some();
            }
        }
        if hit {
            removed = true;
            if parts.len() == 1 && parts[0]["type"] == "text" {
                let t = parts[0]["text"].clone();
                m["content"] = t;
            }
        }
    }
    removed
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

#[derive(Debug)]
pub enum Ev {
    Reasoning(String),
    Text(String),
    Pending,
    Tool(Value),
    Usage([u64; 5]),
    Done(String),
    Error(u32, String),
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
        let mut sse = Sse::default();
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

/// 流式增量累积；某个工具调用的参数一完整就立刻交出（边生成边执行）。
#[derive(Default)]
struct Sse {
    calls: Vec<(String, String, String, bool)>,
    finish: String,
    /// `act` 调用里已经交出去的步骤数
    released: HashMap<usize, usize>,
}

impl Sse {
    /// `act` 的步骤写完一个就交出一个：模型还在思考后续步骤时，前面的已经在执行。
    fn steps(&mut self, i: usize) -> Vec<Ev> {
        let c = &mut self.calls[i];
        if c.0.is_empty() {
            c.0 = format!("call_{i}_{}", crate::now_ms());
        }
        let steps = stream::complete_steps(&c.2);
        let done = self.released.entry(i).or_default();
        let out = steps.iter().enumerate().skip(*done).map(|(n, s)| Ev::Tool(stream::step_to_call(&c.0, n, s))).collect();
        *done = (*done).max(steps.len());
        out
    }

    fn complete(&mut self, upto: usize) -> Vec<Ev> {
        let mut out = Vec::new();
        for i in 0..upto.min(self.calls.len()) {
            if !self.calls[i].3 && self.calls[i].1 == "act" {
                out.extend(self.steps(i));
                if self.released.get(&i).copied().unwrap_or(0) > 0 {
                    self.calls[i].3 = true;
                }
            }
            let c = &mut self.calls[i];
            if !c.3 && !c.1.is_empty() {
                let args = if c.2.trim().is_empty() { "{}".to_string() } else { c.2.clone() };
                if serde_json::from_str::<Value>(&args).is_ok() {
                    c.3 = true;
                    let id = if c.0.is_empty() { format!("call_{i}_{}", crate::now_ms()) } else { c.0.clone() };
                    out.push(Ev::Tool(json!({ "id": id, "type": "function", "function": { "name": c.1, "arguments": args } })));
                }
            }
        }
        out
    }

    fn feed(&mut self, data: &str) -> Vec<Ev> {
        if data == "[DONE]" {
            return self.close();
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return vec![] };
        if let Some(e) = v.get("error") {
            return vec![Ev::Error(e["status"].as_u64().unwrap_or(0) as u32, e["message"].as_str().unwrap_or("server error").into())];
        }
        let mut out = Vec::new();
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(t) = delta["reasoning_content"].as_str().or(delta["reasoning"].as_str()).filter(|t| !t.is_empty()) {
            out.push(Ev::Reasoning(t.into()));
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            out.push(Ev::Text(t.into()));
        }
        for tc in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = tc["index"].as_u64().unwrap_or(0) as usize;
            if index >= 64 {
                continue;
            }
            if index >= self.calls.len() {
                out.extend(self.complete(self.calls.len()));
                self.calls.resize(index + 1, Default::default());
                out.push(Ev::Pending);
            }
            let c = &mut self.calls[index];
            if let Some(id) = tc["id"].as_str().filter(|s| !s.is_empty()) {
                c.0 = id.into();
            }
            if let Some(n) = tc["function"]["name"].as_str().filter(|s| !s.is_empty()) {
                c.1 = n.into();
            }
            if let Some(a) = tc["function"]["arguments"].as_str() {
                c.2.push_str(a);
                if c.1 == "act" {
                    if a.contains('}') {
                        out.extend(self.steps(index));
                    }
                } else if a.trim_end().ends_with('}') {
                    out.extend(self.complete(index + 1));
                }
            }
        }
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = f.into();
            // 长度截断时残缺命令绝不执行
            if f != "length" {
                out.extend(self.complete(self.calls.len()));
            }
        }
        if v["usage"].is_object() {
            let u = &v["usage"];
            let n = |x: &Value| x.as_u64().unwrap_or(0);
            out.push(Ev::Usage([
                n(&u["total_tokens"]),
                n(&u["prompt_tokens_details"]["cached_tokens"]),
                n(&u["prompt_tokens"]),
                n(&u["completion_tokens"]),
                n(&u["prompt_tokens_details"]["cache_creation_input_tokens"]),
            ]));
        }
        out
    }

    fn close(&mut self) -> Vec<Ev> {
        if self.finish.is_empty() {
            return vec![Ev::Error(0, "Response stream ended early".into())];
        }
        vec![Ev::Done(self.finish.clone())]
    }
}

#[derive(Default)]
pub struct Reply {
    pub content: String,
    pub reasoning: String,
    pub calls: Vec<Value>,
    pub usage: [u64; 5],
    pub finish: String,
    pub ttft: u64,
    pub elapsed: u64,
    pub lanes: usize,
    pub route: String,
    pub routes: usize,
}

pub trait Sink {
    fn delta(&mut self, kind: &str, text: &str);
    fn tool(&mut self, call: &Value);
    fn stop(&self) -> bool;
}

/// 一轮模型调用。首个产出内容的路由胜出，其余取消，只执行胜者的动作。
pub fn turn(c: &Config, messages: &mut Vec<Value>, tools: &[Value], sink: &mut dyn Sink) -> R<Reply> {
    let routes = routes(c)?;
    let distinct = routes.iter().map(Route::id).collect::<std::collections::HashSet<_>>().len();
    let mut race = c.int("race", 2).clamp(1, 4) as usize;
    if routes[0].url.starts_with("ws") && distinct < 2 {
        race = 1;
    }
    let hedge = c.int("hedgeMs", 800).max(0) as u128;
    let stall_ms = c.int("stallMs", 45_000).max(5_000) as i32;
    let clock = Instant::now();
    let (tx, rx) = channel::<(usize, Ev)>();
    let mut lanes: Vec<Option<(Route, Arc<net::Handle>)>> = Vec::new();
    let mut winner: Option<usize> = None;
    let mut reply = Reply { routes: routes.len(), ..Default::default() };
    let mut failures = 0;
    let mut unmarked = false;
    let mut unvideoed = false;
    let mut started = 0usize;
    macro_rules! open {
        () => {{
            let route = routes[started % routes.len()].clone();
            let body = if route.url.starts_with("ws") {
                Arc::new(crate::omni::realtime_body(c, messages, tools))
            } else {
                Arc::new(request_body(c, &route, messages, tools, 32768))
            };
            let slot = Arc::new(net::Handle::default());
            lane(route.clone(), body, tx.clone(), lanes.len(), slot.clone(), stall_ms);
            lanes.push(Some((route, slot)));
            started += 1;
        }};
    }
    let cancel = |lanes: &mut Vec<Option<(Route, Arc<net::Handle>)>>, keep: Option<usize>| {
        for (i, l) in lanes.iter_mut().enumerate() {
            if Some(i) != keep && let Some((_, h)) = l.take() {
                h.close();
            }
        }
    };
    open!();
    loop {
        if sink.stop() {
            cancel(&mut lanes, None);
            return Err("NIMBUS_STOP".into());
        }
        let live = lanes.iter().filter(|l| l.is_some()).count();
        if winner.is_none() && race > 1 && live < race && started < race {
            let next = routes[started % routes.len()].id();
            let mut wait = hedge;
            if c.string("duplicateHedge", "adaptive") != "immediate" && lanes.iter().flatten().any(|l| l.0.id() == next) {
                let t = stat(&next).ttft;
                wait = wait.max(if t <= 0.0 { 2500 } else { (2.0 * t).clamp(1000.0, 8000.0) as u128 });
            }
            if clock.elapsed().as_millis() >= wait * started as u128 {
                open!();
            }
        }
        if winner.is_none() && clock.elapsed().as_millis() > stall_ms as u128 + 5_000 {
            cancel(&mut lanes, None);
            return Err("The model did not respond in time".into());
        }
        let Ok((id, e)) = rx.recv_timeout(Duration::from_millis(20)) else { continue };
        if lanes[id].is_none() || winner.is_some_and(|w| w != id) {
            continue;
        }
        if let Ev::Error(status, message) = e {
            let (route, handle) = lanes[id].take().unwrap();
            handle.close();
            note_failure(&route.id(), status);
            failures += 1;
            // 服务端拒绝缓存标记：还原格式后重发
            if status == 400 && !unmarked && message.to_lowercase().contains("cache") && strip_cache_marks(messages) {
                unmarked = true;
                winner = None;
                open!();
                continue;
            }
            // 接口不接受视频帧序列：去掉视频、只用截图重发
            if status == 400 && !unvideoed && stream::strip_video(messages) {
                unvideoed = true;
                winner = None;
                open!();
                continue;
            }
            // 已经吐出内容的流中断：保留完整动作，不重发
            if winner == Some(id) {
                if !reply.calls.is_empty() {
                    reply.finish = "interrupted".into();
                    break;
                }
                if !reply.content.is_empty() {
                    reply.finish = "interrupted".into();
                    break;
                }
                winner = None;
            }
            if lanes.iter().any(Option::is_some) {
                continue;
            }
            let retryable = status == 0 || status == 429 || status >= 500 || ((status == 401 || status == 403) && distinct > failures);
            if !retryable || failures >= 4.max(distinct + 1) {
                let explain = match status {
                    401 => "Invalid API Key (HTTP 401). Check the key and region in Settings. ",
                    403 => "Access denied or free quota exhausted (HTTP 403). Check billing in the Model Studio console. ",
                    429 => "Rate limited (HTTP 429). ",
                    _ => "",
                };
                return Err(format!("{explain}HTTP {status}: {message}"));
            }
            if status == 429 || status == 0 || status >= 500 {
                let until = Instant::now() + Duration::from_millis(400 * failures as u64);
                while Instant::now() < until && !sink.stop() {
                    std::thread::sleep(Duration::from_millis(30));
                }
            }
            open!();
            continue;
        }
        if winner.is_none() {
            winner = Some(id);
            reply.ttft = clock.elapsed().as_millis() as u64;
            let route = lanes[id].as_ref().unwrap().0.clone();
            reply.route = route.label();
            note_success(&route.id(), reply.ttft as f64);
            cancel(&mut lanes, winner);
        }
        match e {
            Ev::Reasoning(t) => {
                reply.reasoning.push_str(&t);
                sink.delta("thinking", &t);
            }
            Ev::Text(t) => {
                reply.content.push_str(&t);
                sink.delta("text", &t);
            }
            Ev::Pending => sink.delta("tool_pending", ""),
            Ev::Tool(call) => {
                for call in stream::expand(&call) {
                    reply.calls.push(call.clone());
                    sink.tool(&call);
                }
            }
            Ev::Usage(u) => reply.usage = u,
            Ev::Done(f) => {
                reply.finish = f;
                break;
            }
            Ev::Error(..) => unreachable!(),
        }
    }
    cancel(&mut lanes, None);
    reply.elapsed = clock.elapsed().as_millis() as u64;
    reply.lanes = started.max(1);
    Ok(reply)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_runs_when_arguments_complete_and_not_when_truncated() {
        let mut s = Sse::default();
        let ev = s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"click","arguments":"{\"x\":1}"}}]}}]}"#);
        assert!(ev.iter().any(|e| matches!(e, Ev::Tool(_))));
        let mut s = Sse::default();
        s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"run_powershell","arguments":"{\"command\":\"Remove"}}]},"finish_reason":"length"}]}"#);
        assert!(s.close().iter().all(|e| !matches!(e, Ev::Tool(_))));
    }

    #[test]
    fn batch_steps_are_released_while_the_reply_is_still_streaming() {
        let mut s = Sse::default();
        let ev = s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"act","arguments":"{\"steps\":[{\"do\":\"click\",\"x\":1},"}}]}}]}"#);
        assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Tool(_))).count(), 1);
        let ev = s.feed(r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"do\":\"wait\",\"ms\":5}]}"}}]},"finish_reason":"tool_calls"}]}"#);
        assert_eq!(ev.iter().filter(|e| matches!(e, Ev::Tool(_))).count(), 1);
    }
}
