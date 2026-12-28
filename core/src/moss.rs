//! MOSS-Live-1.1 实时协议（`/v1/realtime`，WebSocket）：客户端事件、历史增量同步、服务端事件解析。
//! 纯逻辑、无系统调用——Windows 程序与浏览器模拟器（WASM）编译的是同一份。
//!
//! 文字下任务（`conversation.item.create`），从不开麦克风；截图作为 `input_image` 发送；
//! 动作走原生工具调用，参数一写完就执行。模型只能输出“语音 + 文本”，语音收到即确认、直接丢弃。
//! 接口文档：https://platform.moss.cn/docs/reference/moss-live

pub use crate::session::{Entry, Profile, Rejected, Toolset, configure};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub const MODEL: &str = "moss-live-1.1";
/// 被服务端拒绝的工具名加此前缀重新注册，收到调用时去掉
pub const PREFIX: &str = "pc_";
/// 国内站点。第一个是现行文档的域名，第二个是同一平台的另一个域名，线路择优时一起实测。
pub const HOSTS: [&str; 2] = ["api.moss.cn", "api.mosi.cn"];
/// 一次回复最多执行的动作数（防止模型复读）
pub const MAX_CALLS: usize = 12;
/// 单条文本消息上限 8000 字符，留余量
pub const TEXT_LIMIT: usize = 7800;
/// 会话指令上限 16000 字符
pub const INSTRUCTION_LIMIT: usize = 15800;
/// 没有收到结束事件时，最后一个动作之后再等多久就开始执行下一步
pub const CALL_QUIET_MS: u64 = 350;

/// 实时接口地址。留空走默认域名；可填域名、`https://…/v1` 或完整的 `wss://…/v1/realtime`。
pub fn url(custom: &str) -> String {
    let custom = custom.trim().trim_end_matches('/');
    let custom = custom.split('?').next().unwrap_or("");
    let base = if custom.is_empty() {
        format!("wss://{}/v1/realtime", HOSTS[0])
    } else if let Some(rest) = custom.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = custom.strip_prefix("http://") {
        format!("ws://{rest}")
    } else if custom.contains("://") {
        custom.into()
    } else {
        format!("wss://{custom}")
    };
    let base = match base.split_once("://").map(|x| x.1) {
        Some(rest) if !rest.contains('/') => format!("{base}/v1/realtime"),
        _ if base.ends_with("/v1") => format!("{base}/realtime"),
        _ => base,
    };
    format!("{base}?model={MODEL}")
}

/// 同一主机的 HTTPS 地址：只用来实测线路往返（不建立会话、不计费）。
pub fn probe_url(ws: &str) -> String {
    let (scheme, rest) = ws.split_once("://").unwrap_or(("wss", ws));
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    format!("{}://{host}/v1/models", if scheme == "ws" { "http" } else { "https" })
}

/// 是否为模思官方主机（决定是否做线路择优）。只看主机名。
pub fn is_moss(url: &str) -> bool {
    let host = url.split_once("://").map_or("", |x| x.1).split(['/', '?', '#']).next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    host.ends_with(".moss.cn") || host.ends_with(".mosi.cn")
}

/// 线路实测择优。输入为热连接往返毫秒（`None` = 不通）；返回是否直连（绕过系统代理）。
/// 差距在 15 ms 内保持系统设置。
pub fn prefer_direct(system: Option<u64>, direct: Option<u64>) -> bool {
    match (system, direct) {
        (Some(s), Some(d)) => d + 15 < s,
        (None, Some(_)) => true,
        _ => false,
    }
}

/// 是否需要“仔细想”。MOSS-Live 没有思考强度参数，这里只决定要不要在观察里加提示语。
pub fn careful(mode: &str, trouble: bool) -> bool {
    mode == "on" || (mode != "off" && trouble)
}

/// 本轮结果
#[derive(Default)]
pub struct Reply {
    pub content: String,
    pub calls: Vec<Value>,
    pub finish: String,
    /// 发出 `response.create` 到首个模型输出（文字、语音或工具调用）的毫秒数
    pub ttft: u64,
    /// 到首个可执行动作的毫秒数
    pub first_action: u64,
    pub elapsed: u64,
    /// 本次会话从 `session_attached` 起的计费毫秒数
    pub billed_ms: u64,
    pub route: String,
}

pub trait Sink {
    fn delta(&mut self, kind: &str, text: &str);
    fn tool(&mut self, call: &Value);
    fn stop(&self) -> bool;
}

// ── 客户端事件 ──
pub fn attach() -> Value {
    json!({ "action": "attach_session", "session_id": null })
}

pub fn close() -> Value {
    json!({ "action": "session.close" })
}

/// OpenAI 风格工具表 → MOSS 工具表。`batch` 时附加 `act`：一次调用带一串动作，省掉逐步往返。
pub fn tools(schema: &[Value], batch: bool) -> Vec<Value> {
    let mut out: Vec<Value> = schema.iter().map(|t| json!({ "type": "function", "name": t["function"]["name"], "description": t["function"]["description"], "parameters": t["function"]["parameters"] })).collect();
    if batch && !out.is_empty() {
        out.push(json!({ "type": "function", "name": "act", "description": "Run several predictable actions in order with one call (fastest). Each step is {\"do\": tool name, ...that tool's arguments}, e.g. {\"do\":\"click\",\"element\":3,\"target\":\"7\"}. A failed step cancels the rest.", "parameters": { "type": "object", "properties": { "steps": { "type": "array", "items": { "type": "object" } } }, "required": ["steps"] } }));
    }
    out
}

/// 媒体设置（与会话配置分开确认）。
pub fn media() -> [Value; 2] {
    [
        // 语音我们不播放：用最低码率，少占下行带宽
        json!({ "action": "media.configure", "output_audio": { "format": "opus", "bitrate": 6000 }, "playback": "client" }),
        json!({ "action": "media.output.configure", "delivery_lead_ms": 10000 }),
    ]
}

pub fn message(id: &str, role: &str, content: Value) -> Value {
    json!({ "action": "conversation.item.create", "item": { "type": "message", "id": id, "role": role, "content": content } })
}

pub fn function_output(call_id: &str, output: &str) -> Value {
    json!({ "action": "conversation.item.create", "item": { "type": "function_call_output", "call_id": call_id, "output": cut(output, TEXT_LIMIT) } })
}

/// 工具结果写入确认后让模型继续。
pub fn respond_calls(call_ids: &[String], event_id: &str) -> Value {
    json!({ "action": "response.create", "event_id": event_id, "response": { "call_ids": call_ids } })
}

pub fn respond(instructions: &str, event_id: &str) -> Value {
    json!({ "action": "response.create", "event_id": event_id, "response": { "instructions": cut(instructions, 3900), "interrupt": true } })
}

pub(crate) fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.into(),
        Some(_) => {
            let end = s.char_indices().nth(max.saturating_sub(20)).map_or(s.len(), |x| x.0);
            format!("{}\n…(truncated)", &s[..end])
        }
    }
}

/// OpenAI 风格的 `content`（字符串或片段数组）→ MOSS 片段。文本合计不超限，图片最多 4 张。
pub fn parts(content: &Value) -> Value {
    let mut text = String::new();
    let mut images = Vec::new();
    match content {
        Value::String(s) => text.push_str(s),
        Value::Array(a) => {
            for p in a {
                if let Some(t) = p["text"].as_str() {
                    text.push_str(t);
                } else if let Some(u) = p["image_url"]["url"].as_str() {
                    images.push(json!({ "type": "input_image", "image_url": u }));
                }
            }
        }
        _ => {}
    }
    // 超过 4 张时保留当前画面和最新的几张
    while images.len() > 4 {
        images.remove(1);
    }
    let mut out = vec![json!({ "type": "input_text", "text": cut(&text, TEXT_LIMIT) })];
    out.extend(images);
    Value::Array(out)
}

fn fingerprint(v: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match &v["content"] {
        Value::String(s) => s.hash(&mut h),
        Value::Array(a) => a.iter().for_each(|p| p["text"].as_str().or(p["image_url"]["url"].as_str()).unwrap_or("").hash(&mut h)),
        _ => {}
    }
    h.finish()
}

/// 要发给服务端的增量
#[derive(Default, Debug)]
pub struct Batch {
    pub events: Vec<Value>,
    /// 本批回传了结果的工具调用；非空时须等写入确认再 `response.create{call_ids}`
    pub call_ids: Vec<String>,
}

/// 服务端保存着会话历史：只发新增部分。新会话（断线、确认等待后重连）会自动完整重放。
#[derive(Default)]
pub struct History {
    sent: Vec<u64>,
    /// 下一条 assistant 消息就是服务端刚生成的，不必回传
    echo: bool,
    /// 本会话里服务端下发、尚未回传结果的调用
    pending: Vec<String>,
}

impl History {
    /// 记录服务端下发的调用 ID
    pub fn issued(&mut self, call_id: &str) {
        if !call_id.starts_with(TYPED) && !self.pending.iter().any(|c| c == call_id) {
            self.pending.push(call_id.into());
        }
    }
    /// 一轮回复结束
    pub fn replied(&mut self) {
        self.echo = true;
    }

    /// `messages` 为完整对话（OpenAI 消息格式，首条 system 走会话指令，不在这里发）。
    pub fn sync(&mut self, messages: &[Value], careful: bool) -> Batch {
        let mut out = Batch::default();
        let mut results: Vec<(String, String)> = Vec::new();
        let mut echo = std::mem::take(&mut self.echo);
        let first_new = self.sent.len();
        for (i, m) in messages.iter().enumerate() {
            let role = m["role"].as_str().unwrap_or("");
            let print = fingerprint(m);
            if i < first_new {
                // 旧观察被压成摘要：原位更新，服务端不再保留旧截图
                if self.sent[i] != print && role == "user" {
                    out.events.push(message(&format!("m{i}"), "user", parts(&m["content"])));
                    self.sent[i] = print;
                }
                continue;
            }
            self.sent.push(print);
            match role {
                "user" => {
                    let mut content = parts(&m["content"]);
                    if careful && i + 1 == messages.len() {
                        let text = content[0]["text"].as_str().unwrap_or("");
                        content[0]["text"] = json!(format!("{}\n(Think carefully before acting: check on the screenshot that the previous action had its intended effect. If it did not, find out why and use a different, more precise method. Identify the exact target before you click.)", cut(text, TEXT_LIMIT - 200)));
                    }
                    out.events.push(message(&format!("m{i}"), "user", content));
                }
                "assistant" => {
                    if std::mem::take(&mut echo) {
                        continue;
                    }
                    let mut text = m["content"].as_str().unwrap_or("").to_string();
                    for c in m["tool_calls"].as_array().into_iter().flatten() {
                        text += &format!("\n(called {} {})", c["function"]["name"].as_str().unwrap_or(""), c["function"]["arguments"].as_str().unwrap_or(""));
                    }
                    if !text.trim().is_empty() {
                        out.events.push(message(&format!("m{i}"), "assistant", json!(cut(text.trim(), TEXT_LIMIT))));
                    }
                }
                "tool" => {
                    let id = m["tool_call_id"].as_str().unwrap_or("");
                    let base = id.split('#').next().unwrap_or("").to_string();
                    let text = m["content"].as_str().unwrap_or("").to_string();
                    if !self.pending.contains(&base) {
                        out.events.push(message(&format!("m{i}"), "user", parts(&json!(format!("(result of an earlier action) {text}")))));
                    } else if let Some(r) = results.iter_mut().find(|r| r.0 == base) {
                        r.1 = format!("{}\n{text}", r.1);
                    } else {
                        results.push((base, text));
                    }
                }
                _ => {}
            }
        }
        // 工具结果排在本批最前面；没执行到的调用也要给个交代，否则会话卡住
        if !results.is_empty() {
            for id in &self.pending {
                if !results.iter().any(|r| &r.0 == id) {
                    results.push((id.clone(), "Not executed".into()));
                }
            }
            out.call_ids = results.iter().map(|r| r.0.clone()).collect();
            let mut events: Vec<Value> = results.iter().map(|r| function_output(&r.0, &r.1)).collect();
            events.append(&mut out.events);
            out.events = events;
            self.pending.clear();
        }
        out
    }
}

// ── 服务端事件 ──
#[derive(Debug, PartialEq)]
pub enum Ev {
    Attached(String),
    /// `session.updated`；`Some` = 配置被拒绝的原因
    Configured(Option<String>),
    Created { run_id: String, client_event_id: String },
    Text(String),
    /// 一段语音的回执信息：收到即确认（不播放）
    Audio { run_id: String, turn_id: String, chunk_id: String },
    AudioDone { run_id: String },
    /// 参数已完整的工具调用
    Call { call_id: String, name: String, arguments: String },
    /// `response.done`：本轮工具调用已全部给出
    CallsDone,
    /// 工具结果写入确认
    Written(String),
    Ended { run_id: String, status: String },
    Closed(Value),
    Error { code: String, message: String },
}

#[derive(Default)]
pub struct Parser {
    /// 文本动作模式：从回复文字里提取 JSON 动作
    pub text_tools: bool,
    actions: HashMap<String, Actions>,
    typed: u64,
    turns: HashMap<String, String>,
    text: HashMap<String, String>,
    calls: HashSet<String>,
}

impl Parser {
    /// 语音收到即确认（我们不播放），否则服务端会等播放进度、拖慢下一步。
    pub fn ack(&mut self, ev: &Ev) -> Option<Value> {
        match ev {
            Ev::Audio { run_id, turn_id, chunk_id } => {
                self.turns.insert(run_id.clone(), turn_id.clone());
                Some(json!({ "action": "playback.chunk.completed", "run_id": run_id, "turn_id": turn_id, "chunk_id": chunk_id }))
            }
            Ev::AudioDone { run_id } => self.turns.get(run_id).map(|t| json!({ "action": "playback.completed", "run_id": run_id, "turn_id": t })),
            _ => None,
        }
    }

    pub fn parse(&mut self, raw: &str) -> Vec<Ev> {
        let Ok(v) = serde_json::from_str::<Value>(raw) else { return vec![] };
        let d = if v["data"].is_object() { &v["data"] } else { &v };
        let s = |k: &str| d[k].as_str().unwrap_or("").to_string();
        match v["action"].as_str().or(v["type"].as_str()).unwrap_or("") {
            "session_attached" => vec![Ev::Attached(s("session_id"))],
            "session.updated" => vec![Ev::Configured(d["error"].as_str().filter(|e| !e.is_empty()).map(String::from).or_else(|| d["error"].is_object().then(|| d["error"].to_string())))],
            "response.created" => vec![Ev::Created { run_id: s("run_id"), client_event_id: s("client_event_id") }],
            "output.transcript.updated" | "output.transcript.done" => {
                // 服务端给的是完整快照：换算成增量
                let new = s("text");
                let old = self.text.entry(s("run_id")).or_default();
                let delta = new.strip_prefix(old.as_str()).map(String::from).unwrap_or_else(|| new.clone());
                *old = new;
                if delta.is_empty() {
                    return vec![];
                }
                let mut out = Vec::new();
                if self.text_tools {
                    for (name, args) in self.actions.entry(s("run_id")).or_default().feed(&delta) {
                        self.typed += 1;
                        out.push(Ev::Call { call_id: format!("{TYPED}{}", self.typed), name, arguments: args.to_string() });
                    }
                }
                out.insert(0, Ev::Text(delta));
                out
            }
            "response.audio.context" => vec![Ev::Audio { run_id: s("run_id"), turn_id: s("turn_id"), chunk_id: s("chunk_id") }],
            "response.audio.done" => vec![Ev::AudioDone { run_id: s("run_id") }],
            "response.function_call_arguments.done" => self.call(d).into_iter().collect(),
            "response.done" => {
                let mut out: Vec<Ev> = d["response"]["output"].as_array().into_iter().flatten().filter(|o| o["type"] == "function_call").filter_map(|o| self.call(o)).collect();
                out.push(Ev::CallsDone);
                out
            }
            "conversation.item.created" => d["item"]["call_id"].as_str().map(|c| Ev::Written(c.into())).into_iter().collect(),
            "response.ended" => vec![Ev::Ended { run_id: s("run_id"), status: s("status") }],
            "response.interrupted" => vec![Ev::Ended { run_id: s("run_id"), status: "interrupted".into() }],
            "session.closed" => vec![Ev::Closed(d["usage"].clone())],
            "error" => {
                let e = if d["error"].is_object() { &d["error"] } else { d };
                vec![Ev::Error { code: e["code"].as_str().unwrap_or("").into(), message: e["message"].as_str().unwrap_or("").into() }]
            }
            _ => vec![],
        }
    }

    fn call(&mut self, d: &Value) -> Option<Ev> {
        let call_id = d["call_id"].as_str().filter(|c| !c.is_empty())?.to_string();
        let name = unalias(d["name"].as_str().filter(|n| !n.is_empty())?).to_string();
        let arguments = d["arguments"].as_str().map_or_else(|| d["arguments"].to_string(), String::from);
        self.calls.insert(call_id.clone()).then_some(Ev::Call { call_id, name, arguments })
    }
}

/// 一个服务端调用 → 本地要执行的动作（`act` 展开，ID 为 `call#序号`）。参数坏了原样交给执行层报错。
pub fn local_calls(call_id: &str, name: &str, arguments: &str) -> Vec<Value> {
    let raw = arguments.trim();
    let call = |id: String, name: &str, args: String| json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args } });
    match serde_json::from_str::<Value>(if raw.is_empty() { "{}" } else { raw }) {
        Ok(args) if args.is_object() => {
            let list = expand(name, args);
            match list.len() {
                0 => vec![call(call_id.into(), name, "{}".into())],
                1 if name != "act" => vec![call(call_id.into(), &list[0].0, list[0].1.to_string())],
                _ => list.iter().enumerate().map(|(i, (n, a))| call(format!("{call_id}#{i}"), n, a.to_string())).collect(),
            }
        }
        _ => vec![call(call_id.into(), name, raw.into())],
    }
}

/// 判断一轮回复何时结束。
#[derive(Default)]
pub struct Round {
    pub event_id: String,
    run_id: String,
    pub calls: usize,
    done: bool,
    ended: bool,
    pub status: String,
}

impl Round {
    pub fn new(event_id: &str) -> Self {
        Round { event_id: event_id.into(), ..Default::default() }
    }
    pub fn feed(&mut self, ev: &Ev) {
        match ev {
            Ev::Created { run_id, client_event_id } if client_event_id == &self.event_id || (self.run_id.is_empty() && client_event_id.is_empty()) => self.run_id = run_id.clone(),
            Ev::Call { .. } => self.calls += 1,
            Ev::CallsDone => self.done = self.calls > 0,
            // 上一轮迟到的结束事件不算数
            Ev::Ended { run_id, status } if !self.run_id.is_empty() && run_id == &self.run_id => (self.ended, self.status) = (true, status.clone()),
            _ => {}
        }
    }
    /// `quiet_ms`：距最后一条服务端事件的时间。
    pub fn finished(&self, quiet_ms: u64) -> bool {
        if self.calls > 0 { self.done || self.ended || quiet_ms >= CALL_QUIET_MS } else { self.ended && quiet_ms >= 120 }
    }
}

/// 文本动作模式里本地编的调用号（服务端不认识）
const TYPED: &str = "txt-";

fn unalias(name: &str) -> &str {
    name.strip_prefix(PREFIX).unwrap_or(name)
}

/// `act` 批量展开成单个动作；其余原样归一化。
pub fn expand(name: &str, args: Value) -> Vec<(String, Value)> {
    if name == "act" {
        return args["steps"].as_array().cloned().unwrap_or_default().into_iter().filter_map(named).collect();
    }
    vec![(name.into(), normalize(args))]
}

/// `{"do":"click",…}` 或 `{"name":…,"arguments":…}` → `(工具名, 参数)`。
fn named(v: Value) -> Option<(String, Value)> {
    let Value::Object(mut m) = v else { return None };
    let (name, args) = match m.remove("do") {
        Some(Value::String(n)) => (n, Value::Object(m)),
        _ => (m.get("name")?.as_str()?.to_string(), m.get("arguments")?.clone()),
    };
    Some((unalias(&name).to_string(), normalize(args)))
}

/// 正文里逐个闭合的 JSON 动作对象。
#[derive(Default)]
pub struct Actions {
    buf: String,
    scan: usize,
    start: usize,
    depth: usize,
    string: bool,
    escape: bool,
}

impl Actions {
    pub fn feed(&mut self, delta: &str) -> Vec<(String, Value)> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        let bytes = self.buf.as_bytes();
        for i in self.scan..bytes.len() {
            let b = bytes[i];
            if self.string {
                if self.escape {
                    self.escape = false;
                } else if b == b'\\' {
                    self.escape = true;
                } else if b == b'"' {
                    self.string = false;
                }
            } else if b == b'"' && self.depth > 0 {
                self.string = true;
            } else if b == b'{' {
                if self.depth == 0 {
                    self.start = i;
                }
                self.depth += 1;
            } else if b == b'}' && self.depth > 0 {
                self.depth -= 1;
                if self.depth == 0 && let Ok(v) = serde_json::from_str::<Value>(&self.buf[self.start..=i]) {
                    if v["do"] == "act" {
                        out.extend(expand("act", v));
                    } else {
                        out.extend(named(v));
                    }
                }
            }
        }
        self.scan = bytes.len();
        out
    }
}

/// 模型偶尔把数字和布尔写成字符串或小数（`"element":"3"`、`"sensitive":"true"`）。
/// 执行层按类型读取，不归一化会丢参数；`sensitive` 读不出来还会绕过确认，所以除明确的“否”外一律按敏感处理。
pub fn normalize(mut args: Value) -> Value {
    let Some(m) = args.as_object_mut() else { return args };
    split_points(m);
    for (key, v) in m.iter_mut() {
        let word = v.as_str().map(|s| s.trim().to_ascii_lowercase());
        match key.as_str() {
            "element" | "from_element" | "to_element" | "amount" | "ms" | "count" | "id" | "timeout_ms" | "seconds" | "hold_ms" => {
                let n = word.as_deref().map(|s| s.trim_start_matches('#')).and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64());
                if let Some(n) = n.filter(|n| n.fract() == 0.0 && (0.0..1e9).contains(n)) {
                    *v = json!(n as u64);
                }
            }
            "sensitive" => {
                let no = matches!(v, Value::Null | Value::Bool(false)) || v.as_f64() == Some(0.0) || matches!(word.as_deref(), Some("" | "false" | "no" | "0" | "否"));
                *v = json!(!no);
            }
            "press_enter" | "clear" | "success" => match word.as_deref() {
                Some("true" | "yes") => *v = json!(true),
                Some("false" | "no") => *v = json!(false),
                _ => {}
            },
            _ => {}
        }
    }
    args
}

/// 视觉模型偶尔按定位格式给坐标（`"x":[500,300]`、`"point_2d":[…]`、`"bbox_2d":[…]`）。
/// 拆回 `x`、`y`；框取中心。已有数值 `x`、`y` 时不改动。
fn split_points(m: &mut serde_json::Map<String, Value>) {
    if m.get("x").is_some_and(Value::is_number) && m.get("y").is_some_and(Value::is_number) {
        return;
    }
    let found = ["x", "coordinate", "point", "point_2d", "bbox_2d"].iter().find_map(|k| {
        let v: Vec<f64> = m.get(*k)?.as_array()?.iter().map(Value::as_f64).collect::<Option<_>>()?;
        match v[..] {
            [x, y] => Some((*k, x, y)),
            [x1, y1, x2, y2] => Some((*k, (x1 + x2) / 2.0, (y1 + y2) / 2.0)),
            _ => None,
        }
    });
    if let Some((key, x, y)) = found {
        m.remove(key);
        m.insert("x".into(), json!(x));
        m.insert("y".into(), json!(y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(action: &str, data: Value) -> String {
        json!({ "action": action, "data": data }).to_string()
    }

    #[test]
    fn endpoints() {
        assert_eq!(url(""), "wss://api.moss.cn/v1/realtime?model=moss-live-1.1");
        assert_eq!(url("api.mosi.cn"), "wss://api.mosi.cn/v1/realtime?model=moss-live-1.1");
        assert_eq!(url("http://127.0.0.1:9/v1"), "ws://127.0.0.1:9/v1/realtime?model=moss-live-1.1");
        assert_eq!(probe_url(&url("")), "https://api.moss.cn/v1/models");
        assert!(is_moss(&url("")) && !is_moss("wss://evil.example/.moss.cn") && !is_moss("wss://moss.cn.evil.com/x"));
        assert!(prefer_direct(Some(220), Some(30)) && !prefer_direct(Some(40), Some(30)));
    }

    #[test]
    fn text_task_with_screenshot_then_tool_results() {
        let mut h = History::default();
        let shot = json!({ "role": "user", "content": [{ "type": "text", "text": "open notepad" }, { "type": "image_url", "image_url": { "url": "data:image/jpeg;base64,AA" } }] });
        let system = json!({ "role": "system", "content": "s" });
        let first = h.sync(&[system.clone(), shot.clone()], false);
        assert_eq!(first.events.len(), 1);
        assert_eq!(first.events[0]["item"]["content"][1]["type"], "input_image");
        assert!(first.call_ids.is_empty());
        h.issued("c1");
        h.issued("c2");
        h.replied();
        let digest = json!({ "role": "user", "content": "open notepad\n[Memory #M1]" });
        let chat = vec![system, digest, json!({ "role": "assistant", "content": "", "tool_calls": [] }), json!({ "role": "tool", "tool_call_id": "c1#0", "content": "ok a" }),
            json!({ "role": "tool", "tool_call_id": "c1#1", "content": "ok b" }), json!({ "role": "user", "content": "[Current observation]" })];
        let next = h.sync(&chat, true);
        assert_eq!(next.call_ids, vec!["c1".to_string(), "c2".into()]);
        assert_eq!(next.events[0]["item"]["output"], "ok a\nok b");
        assert_eq!(next.events[1]["item"]["output"], "Not executed");
        assert_eq!(next.events[2]["item"]["id"], "m1", "old screenshot is replaced in place");
        assert!(next.events[3]["item"]["content"][0]["text"].as_str().unwrap().contains("Think carefully"));
        assert_eq!(next.events.len(), 4, "the server's own reply is not echoed back");
        // 新会话：完整重放
        let replay = History::default().sync(&chat, false);
        assert!(replay.call_ids.is_empty() && replay.events.len() == 4);
    }

    #[test]
    fn events_calls_and_round_end() {
        let mut p = Parser::default();
        let mut round = Round::new("r1");
        let mut all = Vec::new();
        for raw in [
            ev("response.ended", json!({ "run_id": "old", "status": "completed" })),
            ev("response.created", json!({ "run_id": "a", "client_event_id": "r1" })),
            ev("output.transcript.updated", json!({ "run_id": "a", "text": "好" })),
            ev("output.transcript.updated", json!({ "run_id": "a", "text": "好的" })),
            ev("response.function_call_arguments.done", json!({ "call_id": "c1", "name": "act", "arguments": "{\"steps\":[{\"do\":\"click\",\"element\":\"3\"},{\"do\":\"observe\"}]}" })),
        ] {
            for e in p.parse(&raw) {
                round.feed(&e);
                all.push(e);
            }
        }
        assert!(all.contains(&Ev::Text("的".into())));
        assert!(!round.finished(0) && round.finished(CALL_QUIET_MS));
        let done = p.parse(&ev("response.done", json!({ "response": { "output": [{ "type": "function_call", "call_id": "c1", "name": "act", "arguments": "{}" }] } })));
        assert_eq!(done, vec![Ev::CallsDone], "same call is not run twice");
        round.feed(&done[0]);
        assert!(round.finished(0));
        let local = local_calls("c1", "act", "{\"steps\":[{\"do\":\"click\",\"element\":\"3\",\"sensitive\":\"true\"},{\"do\":\"observe\"}]}");
        assert_eq!(local[0]["id"], "c1#0");
        assert_eq!(serde_json::from_str::<Value>(local[0]["function"]["arguments"].as_str().unwrap()).unwrap(), json!({ "element": 3, "sensitive": true }));
        assert_eq!(local_calls("c2", "click", "{bad")[0]["function"]["arguments"], "{bad");
    }

    #[test]
    fn errors_and_configuration() {
        let mut p = Parser::default();
        assert_eq!(p.parse(&ev("error", json!({ "error": { "code": "invalid_item", "message": "no" } }))), vec![Ev::Error { code: "invalid_item".into(), message: "no".into() }]);
        assert_eq!(p.parse(&ev("session.updated", json!({ "error": "" }))), vec![Ev::Configured(None)]);
        assert_eq!((careful("auto", true), careful("auto", false), careful("off", true), careful("on", false)), (true, false, false, true));
    }

    #[test]
    fn point_formats_become_x_and_y() {
        assert_eq!(normalize(json!({ "x": [500, 300] })), json!({ "x": 500.0, "y": 300.0 }));
        assert_eq!(normalize(json!({ "bbox_2d": [100, 200, 300, 400], "target": "OK" })), json!({ "target": "OK", "x": 200.0, "y": 300.0 }));
    }

    #[test]
    fn renamed_tools_map_back() {
        let mut p = Parser::default();
        let call = ev("response.function_call_arguments.done", json!({ "call_id": "c1", "name": "pc_wait", "arguments": "{\"ms\":5}" }));
        assert_eq!(p.parse(&call), vec![Ev::Call { call_id: "c1".into(), name: "wait".into(), arguments: "{\"ms\":5}".into() }]);
        let batch = local_calls("c2", "act", "{\"steps\":[{\"do\":\"pc_click\",\"element\":2}]}");
        assert_eq!(batch[0]["function"]["name"], "click");
    }

    #[test]
    fn text_actions_become_calls() {
        let mut p = Parser::default();
        p.text_tools = true;
        let part = |t: &str| ev("output.transcript.updated", json!({ "run_id": "a", "text": t }));
        let first = p.parse(&part("{\"do\":\"click\",\"x\":5"));
        assert!(!first.iter().any(|e| matches!(e, Ev::Call { .. })));
        let second = p.parse(&part("{\"do\":\"click\",\"x\":5,\"y\":6,\"target\":\"OK\"}"));
        let Some(Ev::Call { call_id, name, .. }) = second.iter().find(|e| matches!(e, Ev::Call { .. })) else { panic!("{second:?}") };
        assert_eq!((call_id.as_str(), name.as_str()), ("txt-1", "click"));
        // 文本动作没有服务端调用号：结果按普通消息回传
        let mut h = History::default();
        h.issued(call_id);
        let chat = [json!({ "role": "tool", "tool_call_id": call_id, "content": "Clicked" })];
        let next = h.sync(&chat, false);
        assert!(next.call_ids.is_empty() && next.events[0]["item"]["role"] == "user");
    }

}
