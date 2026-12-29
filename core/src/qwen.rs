//! 千问 `qwen3.8-flash`（阿里云百炼 OpenAI 兼容接口）协议层：
//! 请求体（原生 Function Calling）、SSE 流、动作增量解析、动作映射、原生多轮消息。
//! 纯逻辑、无系统调用——Windows 程序与浏览器模拟器（WASM）编译的是同一份代码。
//! 接口文档：https://help.aliyun.com/zh/model-studio/qwen3-8-flash
use crate::lenient;
use serde_json::{Map, Value, json};

/// API 模型名
pub const MODEL: &str = "qwen3.8-flash";
/// 界面与日志显示名
pub const MODEL_NAME: &str = "Qwen3.8-Flash";
pub const HOST: &str = "dashscope.aliyuncs.com";
/// 接口允许的最大回复长度；超过会被直接拒绝（HTTP 400）
pub const MAX_OUTPUT: i64 = 131_072;
/// 一次回复最多执行的动作数（防止模型复读）
pub const MAX_CALLS: usize = 24;
/// 连点间隔范围（毫秒）
pub const CLICK_INTERVAL: (u64, u64) = (12, 30);
/// 单价：人民币元 / 百万 Token（未命中缓存输入, 命中缓存输入, 输出），华北2（北京）原价。思考内容按输出计费。
pub const PRICE: (f64, f64, f64) = (0.8, 0.1, 2.7);

pub fn click_interval(ms: i64) -> u64 {
    (ms.max(0) as u64).clamp(CLICK_INTERVAL.0, CLICK_INTERVAL.1)
}

// ── 接口地址 ──

/// 旧版为其他厂商保存的接口地址一律忽略，避免百炼 Key 发给别的厂商。
pub fn foreign_endpoint(custom: &str) -> bool {
    let c = custom.to_ascii_lowercase();
    ["deepseek", "moss", "mosi", "tencent", "hunyuan", "wss://"].iter().any(|w| c.contains(w))
}

/// 主机名（不含端口）是否属于阿里云百炼 / 千问
fn official_host(host: &str) -> bool {
    let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    host == HOST || host.ends_with(".aliyuncs.com") || host.ends_with(".qianwenaiapi.com")
}

/// 留空 = 官方 `https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions`。
/// 也可填业务空间域名（`{WorkspaceId}.cn-beijing.maas.aliyuncs.com`）、`https://…/v1` 或完整的 `…/chat/completions`。
pub fn url(custom: &str) -> String {
    let custom = custom.trim().trim_end_matches('/');
    let base = if custom.is_empty() || foreign_endpoint(custom) {
        format!("https://{HOST}")
    } else if custom.contains("://") {
        custom.into()
    } else {
        format!("https://{custom}")
    };
    if base.ends_with("/chat/completions") {
        return base;
    }
    // 百炼域名只写到主机名时补上 OpenAI 兼容路径
    let bare = base.split_once("://").is_some_and(|(_, rest)| !rest.contains('/') && official_host(rest));
    if bare { format!("{base}/compatible-mode/v1/chat/completions") } else { format!("{base}/chat/completions") }
}

/// 同一主机的模型列表地址：用来实测线路往返并预热连接（不消耗 Token、不发送屏幕）。
pub fn probe_url(chat: &str) -> String {
    format!("{}/models", chat.strip_suffix("/chat/completions").unwrap_or(chat))
}

/// 是否为百炼官方主机（决定是否做线路择优）。只看主机名。
pub fn is_official(url: &str) -> bool {
    official_host(url.split_once("://").map_or("", |x| x.1).split(['/', '?', '#']).next().unwrap_or(""))
}

/// 线路实测择优。输入为热连接往返毫秒（`None` = 不通）；返回是否换用后者。差距在 15 ms 内不换。
pub fn prefer_direct(system: Option<u64>, direct: Option<u64>) -> bool {
    match (system, direct) {
        (Some(s), Some(d)) => d + 15 < s,
        (None, Some(_)) => true,
        _ => false,
    }
}

/// 本步思考强度，对应接口的 `enable_thinking` + `reasoning_effort`。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Think {
    /// 不思考：首字最快
    #[default]
    Off,
    /// 轻度思考（low）：保持连续操作的节奏
    Low,
    /// 深度思考（medium）
    Medium,
    /// 超级深度思考（xhigh，模型最强档）
    Max,
}

impl Think {
    /// 接口的 `reasoning_effort` 取值，同时也是日志与界面里的档位名
    pub fn effort(self) -> Option<&'static str> {
        match self {
            Think::Off => None,
            Think::Low => Some("low"),
            Think::Medium => Some("medium"),
            Think::Max => Some("xhigh"),
        }
    }
}

/// 本步用哪一档。`trouble` 是连续出问题（失败、没反应、打转）的步数，`step` 从 1 开始。
/// - `smart`（默认）：任务第一步超级深度思考做整体规划，之后轻度思考保证连点节奏；出问题升到深度，连续出问题升到超级深度
/// - `max`：每步超级深度思考
/// - `on`：每步深度思考，连续两步出问题升到超级深度
/// - `auto`：极速档，平时不思考，出问题时才思考
/// - `off`：从不思考
pub fn careful(mode: &str, trouble: u32, step: usize) -> Think {
    match mode {
        "max" => Think::Max,
        "on" if trouble >= 2 => Think::Max,
        "on" => Think::Medium,
        "off" => Think::Off,
        "auto" => match trouble {
            0 => Think::Off,
            1 => Think::Medium,
            _ => Think::Max,
        },
        _ if trouble >= 2 || step <= 1 => Think::Max,
        _ if trouble == 1 => Think::Medium,
        _ => Think::Low,
    }
}

// ── 请求 ──
#[derive(Clone, Copy)]
pub struct Options {
    pub think: Think,
    pub max_tokens: i64,
    /// 允许一次回复给出多个工具调用（连续点击）
    pub parallel: bool,
}

/// `tools` 为空时不带工具字段（复核、子任务等纯文字提问）。
pub fn request(messages: &[Value], tools: &[Value], o: Options) -> Value {
    let mut body = json!({
        "model": MODEL,
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true },
        // 按原始分辨率识别截图，小字和小图标看得清
        "vl_high_resolution_images": true,
        "enable_thinking": o.think != Think::Off,
    });
    // 上限只防止动作被截断，不影响首字时间。`reasoning_effort` 与 `thinking_budget` 不能同时传，这里只传前者
    let max_tokens = match o.think {
        Think::Off => {
            body["temperature"] = json!(0);
            o.max_tokens
        }
        Think::Low => o.max_tokens.max(16_384),
        Think::Medium => o.max_tokens.max(32_768),
        Think::Max => MAX_OUTPUT,
    };
    if let Some(effort) = o.think.effort() {
        body["reasoning_effort"] = json!(effort);
        // 历史里不回传思考内容（省 Token、首字更快），明确告诉接口
        body["preserve_thinking"] = json!(false);
    }
    body["max_tokens"] = json!(max_tokens.min(MAX_OUTPUT));
    if !tools.is_empty() {
        body["tools"] = json!(tools);
        body["parallel_tool_calls"] = json!(o.parallel);
    }
    body
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
}

impl Usage {
    pub fn add(&mut self, o: Usage) {
        self.input += o.input;
        self.output += o.output;
        self.cached += o.cached;
    }
    /// 按官方单价估算（人民币元）
    pub fn cny(&self) -> f64 {
        let miss = self.input.saturating_sub(self.cached);
        (miss as f64 * PRICE.0 + self.cached as f64 * PRICE.1 + self.output as f64 * PRICE.2) / 1e6
    }
}

/// 本轮结果
#[derive(Default)]
pub struct Reply {
    pub content: String,
    pub reasoning_chars: usize,
    pub calls: Vec<Value>,
    /// 模型发出的调用（规范形式）及其对应的本地动作区间 `(起点, 个数)`，用于原生历史消息
    pub model_calls: Vec<(Value, usize, usize)>,
    pub finish: String,
    /// 发出请求到首个模型输出的毫秒数
    pub ttft: u64,
    /// 到首个可执行动作的毫秒数
    pub first_action: u64,
    pub elapsed: u64,
    pub usage: Usage,
    pub route: String,
}

pub trait Sink {
    fn delta(&mut self, kind: &str, text: &str);
    fn tool(&mut self, call: &Value);
    fn stop(&self) -> bool;
}

// ── SSE ──
/// 按行缓冲字节流；网络分包可能切在任意位置（包括汉字中间）。
#[derive(Default)]
pub struct Sse {
    buf: Vec<u8>,
    pub done: bool,
}

impl Sse {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Value> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut start = 0;
        while let Some(n) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let line = String::from_utf8_lossy(&self.buf[start..start + n]);
            if let Some(data) = line.trim().strip_prefix("data:").map(str::trim) {
                if data == "[DONE]" {
                    self.done = true;
                } else if let Ok(v) = serde_json::from_str(data) {
                    out.push(v);
                }
            }
            start += n + 1;
        }
        self.buf.drain(..start);
        out
    }
}

#[derive(Debug, PartialEq)]
pub enum Ev {
    Reasoning(String),
    Text(String),
    /// 一个本地要执行的动作（工具名, 参数）
    Call(String, Value),
    Error(String),
}

/// 一轮流式回复的解码器：文字、思考内容、动作、用量。
#[derive(Default)]
pub struct Decoder {
    pub content: String,
    pub usage: Usage,
    pub finish: String,
    scan: Scanner,
    /// 原生 `tool_calls`：按序号拼接 (名称, 参数)
    native: Vec<(String, String)>,
    /// 已经交出执行的原生调用个数（按序号）
    native_sent: usize,
    emitted: usize,
    /// 本轮所有解析出的调用（规范形式, 本地动作起点, 个数），写进历史用
    canon: Vec<(Value, usize, usize)>,
    /// 思考内容：仅当正文为空且它以完整调用结尾时用来找回动作
    reasoning: String,
}

impl Decoder {
    pub fn chunk(&mut self, v: &Value) -> Vec<Ev> {
        let mut out = Vec::new();
        if v["error"].is_object() {
            out.push(Ev::Error(format!("{} {}", v["error"]["code"].as_str().unwrap_or(""), v["error"]["message"].as_str().unwrap_or(""))));
        }
        if let Some(u) = v["usage"].as_object() {
            let n = |x: &Value| x.as_u64().unwrap_or(0);
            self.usage = Usage {
                input: u.get("prompt_tokens").map_or(0, n),
                output: u.get("completion_tokens").map_or(0, n),
                cached: u.get("prompt_cache_hit_tokens").map_or_else(|| u.get("prompt_tokens_details").map_or(0, |d| n(&d["cached_tokens"])), n),
            };
        }
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(t) = delta["reasoning_content"].as_str().filter(|t| !t.is_empty()) {
            self.reasoning.push_str(t);
            out.push(Ev::Reasoning(t.into()));
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            self.content.push_str(t);
            out.push(Ev::Text(t.into()));
            for raw in self.scan.feed(t) {
                self.emit_raw(raw, &mut out);
            }
        }
        for c in delta["tool_calls"].as_array().into_iter().flatten() {
            let i = c["index"].as_u64().unwrap_or(0).min(63) as usize;
            if self.native.len() <= i {
                self.native.resize(i + 1, Default::default());
            }
            self.native[i].0.push_str(c["function"]["name"].as_str().unwrap_or(""));
            self.native[i].1.push_str(c["function"]["arguments"].as_str().unwrap_or(""));
        }
        self.drain_native(&mut out);
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = f.into();
        }
        out
    }

    fn emit_raw(&mut self, raw: Raw, out: &mut Vec<Ev>) {
        match raw {
            // 参数本身是完整调用、只是少了个括号时补齐（停在字符串中间的不补）
            Raw::Json(raw) => match lenient::repair_json(&raw).and_then(named) {
                Some((name, args)) => self.emit_call(&name, args, out),
                None => {
                    self.emitted += 1;
                    out.push(Ev::Call("invalid".into(), json!({ "raw": raw })));
                }
            },
            Raw::Xml(name, args) => self.emit_call(&name, args, out),
        }
    }

    /// 参数已经是完整 JSON 对象的原生调用按序号立即交出（不等整个回复结束）。
    /// 完整的 JSON 对象不可能是另一个更长对象的前缀，因此能解析成功就说明参数收全了。
    fn drain_native(&mut self, out: &mut Vec<Ev>) {
        while let Some((name, args)) = self.native.get(self.native_sent) {
            if name.is_empty() || !args.trim_end().ends_with('}') {
                break;
            }
            let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(args) else { break };
            let name = name.clone();
            self.native_sent += 1;
            self.emit_call(&name, v, out);
        }
    }

    fn emit_call(&mut self, name: &str, args: Value, out: &mut Vec<Ev>) {
        let calls = map_call(name, args.clone());
        if calls.iter().all(|c| c.0 != "invalid") {
            self.canon.push((lenient::canonical(name, &args), self.emitted, calls.len()));
        }
        for (n, a) in calls {
            self.emitted += 1;
            out.push(Ev::Call(n, a));
        }
    }

    /// 流结束：补上原生工具调用，以及漏写 `<tool_call>` 标签的裸 JSON。
    pub fn finish(&mut self) -> Vec<Ev> {
        let mut out = Vec::new();
        // 模型偶尔少写末尾的花括号：补齐后能完整解析才执行（参数被截断的解析不过）
        if let Some(raw) = self.scan.unclosed()
            && serde_json::from_str::<Value>(&raw).is_ok()
            && self.finish != "length"
        {
            self.emit_raw(Raw::Json(raw), &mut out);
        }
        // 剩下的原生调用：无参数的工具补 `{}`；被长度截断的绝不猜测执行
        for (name, args) in std::mem::take(&mut self.native).into_iter().skip(self.native_sent) {
            let args = if args.trim().is_empty() { "{}".to_string() } else { args };
            let parsed = match serde_json::from_str::<Value>(&args) {
                Ok(v) => Some(v),
                Err(_) if self.finish != "length" => lenient::repair_json(&args),
                Err(_) => None,
            };
            match parsed {
                Some(v @ Value::Object(_)) if !name.is_empty() => self.emit_call(&name, v, &mut out),
                _ => {
                    self.emitted += 1;
                    out.push(Ev::Call("invalid".into(), json!({ "raw": format!("{name} {args}") })));
                }
            }
        }
        if self.emitted == 0 {
            self.salvage(&mut out);
        }
        out
    }

    /// 一个动作都没解析出来时的兜底。旧版在这里静默丢弃，模型和日志都看不到原因。
    fn salvage(&mut self, out: &mut Vec<Ev>) {
        // 漏写标签的裸 JSON
        if !self.content.contains("<tool_call>")
            && let (Some(a), Some(b)) = (self.content.find('{'), self.content.rfind('}'))
            && a < b
            && let Some((name, args)) = serde_json::from_str::<Value>(&self.content[a..=b]).ok().filter(|v| v.get("name").is_some()).and_then(named)
        {
            return self.emit_call(&name, args, out);
        }
        // 只在服务端明确正常结束时继续；截断或断流一律不猜
        if !matches!(self.finish.as_str(), "stop" | "tool_calls") {
            return;
        }
        // 正文空白、动作被写在思考内容末尾
        if self.content.trim().is_empty() {
            let tail = self.reasoning.trim_end();
            if let Some(body) = tail.strip_suffix("</tool_call>")
                && let Some(at) = body.rfind("<tool_call>")
                && let Some((name, args)) = serde_json::from_str::<Value>(body[at + "<tool_call>".len()..].trim()).ok().and_then(named)
            {
                self.emit_call(&name, args, out);
            }
            return;
        }
        // 漏写 `<tool_call>` 外层的 XML 参数格式
        if !self.content.contains("<tool_call")
            && let Some(at) = self.content.find(XML_OPEN)
            && let Xml::Done(_, name, args) = parse_xml(&self.content[at..])
        {
            return self.emit_call(&name, args, out);
        }
        // 明显想调用工具但格式读不懂：把原文交还给模型和日志
        if self.content.contains("<tool_call") || self.content.contains(XML_OPEN) {
            let raw: String = self.content.trim().chars().take(280).collect();
            self.emitted += 1;
            out.push(Ev::Call("invalid".into(), json!({ "raw": raw })));
        }
    }

    /// 写进历史的正文：去掉动作标记，只留模型说的话。
    pub fn spoken(&self) -> String {
        let visible = self.content[..visible_len(&self.content)].trim();
        // 漏写标签的裸 JSON 不重复保留
        if visible.starts_with('{') && !self.canon.is_empty() { String::new() } else { visible.to_string() }
    }

    /// 本轮解析出的调用：(规范形式, 本地动作起点, 个数)
    pub fn model_calls(&self) -> &[(Value, usize, usize)] {
        &self.canon
    }
}

enum Raw {
    Json(String),
    Xml(String, Value),
}

/// 正文里可以展示给用户的长度：到第一个动作标记（含被分包切开的半截标记）为止。
pub fn visible_len(s: &str) -> usize {
    const TAGS: [&str; 2] = ["<tool_call>", XML_OPEN];
    s.match_indices('<').find(|&(i, _)| TAGS.iter().any(|tag| s[i..].starts_with(tag) || tag.starts_with(&s[i..]))).map_or(s.len(), |(i, _)| i)
}

// ── 千问原生 XML 参数格式 ──
// <function=computer_use><parameter=action>left_click</parameter><parameter=coordinate>[1,2]</parameter></function>
const XML_OPEN: &str = "<function=";
const XML_CLOSE: &str = "</function>";
const PARAM_OPEN: &str = "<parameter=";
const PARAM_CLOSE: &str = "</parameter>";
/// 这些参数是文字，原样保留（`"123"`、`[x]` 之类的输入内容不能被当成 JSON）
const TEXT_PARAMS: [&str; 13] = ["action", "text", "content", "value", "target", "command", "title", "query", "context", "name", "view", "status", "direction"];

enum Xml {
    /// (消耗的字节数, 函数名, 参数)
    Done(usize, String, Value),
    /// 还没收全
    More,
    Bad,
}

/// `s` 以 `<function=` 开头。只有看到闭合标记才算完整，截断的内容永远不会执行。
fn parse_xml(s: &str) -> Xml {
    let partial = |rest: &str, tag: &str| rest.len() < tag.len() && tag.starts_with(rest);
    let Some(head) = s.find('>') else { return Xml::More };
    let name = s[XML_OPEN.len()..head].trim().to_string();
    let mut args = Map::new();
    let mut pos = head + 1;
    loop {
        let rest = s[pos..].trim_start();
        let at = s.len() - rest.len();
        if rest.starts_with(XML_CLOSE) {
            return Xml::Done(at + XML_CLOSE.len(), name, Value::Object(args));
        }
        if partial(rest, XML_CLOSE) || partial(rest, PARAM_OPEN) {
            return Xml::More;
        }
        if !rest.starts_with(PARAM_OPEN) {
            return Xml::Bad;
        }
        let Some(key_end) = rest.find('>') else { return Xml::More };
        let key = rest[PARAM_OPEN.len()..key_end].trim().to_string();
        let start = at + key_end + 1;
        // 值里可能出现 `</parameter>` 字样：只认后面紧跟下一个参数或函数结束的那一个
        let mut search = start;
        let end = loop {
            let Some(found) = s[search..].find(PARAM_CLOSE).map(|i| i + search) else { return Xml::More };
            let after = s[found + PARAM_CLOSE.len()..].trim_start();
            if after.starts_with(PARAM_OPEN) || after.starts_with(XML_CLOSE) {
                break found;
            }
            if partial(after, PARAM_OPEN) || partial(after, XML_CLOSE) {
                return Xml::More;
            }
            search = found + PARAM_CLOSE.len();
        };
        let raw = &s[start..end];
        let raw = raw.strip_prefix('\n').unwrap_or(raw);
        let raw = raw.strip_suffix('\n').unwrap_or(raw);
        let value = if TEXT_PARAMS.contains(&key.as_str()) { Value::String(raw.into()) } else { serde_json::from_str(raw.trim()).unwrap_or_else(|_| Value::String(raw.into())) };
        args.insert(key, value);
        pos = end + PARAM_CLOSE.len();
    }
}

/// `<tool_call>` 块里逐个闭合的 JSON 对象：花括号一配平就交出，不等结束标签。
#[derive(Default)]
struct Scanner {
    buf: String,
    pos: usize,
    inside: bool,
    start: usize,
    depth: usize,
    string: bool,
    escape: bool,
}

const OPEN: &[u8] = b"<tool_call>";
const CLOSE: &[u8] = b"</tool_call>";

impl Scanner {
    fn unclosed(&mut self) -> Option<String> {
        if !self.inside || self.depth == 0 || self.string {
            return None;
        }
        let body = self.buf[self.start..].split("</tool_call>").next()?.trim_end();
        let raw = format!("{body}{}", "}".repeat(self.depth));
        self.depth = 0;
        Some(raw)
    }

    fn feed(&mut self, delta: &str) -> Vec<Raw> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        let bytes = self.buf.as_bytes();
        let mut i = self.pos;
        while i < bytes.len() {
            let b = bytes[i];
            if !self.inside {
                if bytes[i..].starts_with(OPEN) {
                    self.inside = true;
                    i += OPEN.len();
                    continue;
                }
                if OPEN.starts_with(&bytes[i..]) {
                    break; // 标签被分包切开，等下一段
                }
            } else if self.string {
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
                if self.depth == 0 {
                    out.push(Raw::Json(self.buf[self.start..=i].to_string()));
                }
            } else if b == b'<' && self.depth == 0 {
                if bytes[i..].starts_with(XML_OPEN.as_bytes()) {
                    match parse_xml(&self.buf[i..]) {
                        Xml::Done(used, name, args) => {
                            out.push(Raw::Xml(name, args));
                            i += used;
                            continue;
                        }
                        Xml::More => break,
                        Xml::Bad => {}
                    }
                }
                if XML_OPEN.as_bytes().starts_with(&bytes[i..]) {
                    break;
                }
                if bytes[i..].starts_with(CLOSE) {
                    self.inside = false;
                    i += CLOSE.len();
                    continue;
                }
                if CLOSE.starts_with(&bytes[i..]) {
                    break;
                }
            }
            i += 1;
        }
        self.pos = i;
        out
    }
}

/// `{"name":…,"arguments":…}` → `(名称, 参数)`
fn named(v: Value) -> Option<(String, Value)> {
    let Value::Object(mut m) = v else { return None };
    // 只给了参数本体：{"action":…}
    let Some(name) = m.get("name").and_then(Value::as_str).map(str::to_string) else {
        return m.contains_key("action").then(|| ("computer_use".to_string(), Value::Object(m)));
    };
    let args = match m.remove("arguments").or_else(|| m.remove("parameters")) {
        Some(Value::String(s)) => lenient::repair_json(&s)?,
        Some(v) => v,
        None => json!({}),
    };
    Some((name, args))
}

// ── 动作映射 ──

fn num(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 1e9 { json!(v as i64) } else { json!(v) }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !matches!(s.trim().to_ascii_lowercase().as_str(), "" | "0" | "false" | "no" | "否"),
        Value::Null => false,
        _ => true,
    }
}

/// 模型常用的按键别名 → 本地键名
fn key_name(k: &str) -> String {
    let lower = k.trim().to_ascii_lowercase();
    let mapped = match lower.as_str() {
        "return" => "enter",
        "page_down" | "pgdn" | "page down" => "pagedown",
        "page_up" | "pgup" | "page up" => "pageup",
        "super" | "windows" | "meta" | "cmd" | "super_l" => "win",
        "arrowup" | "up_arrow" => "up",
        "arrowdown" | "down_arrow" => "down",
        "arrowleft" | "left_arrow" => "left",
        "arrowright" | "right_arrow" => "right",
        "control" | "control_l" | "ctrl_l" => "ctrl",
        "shift_l" => "shift",
        "alt_l" | "option" => "alt",
        "back_space" => "backspace",
        "prtsc" | "print_screen" => "printscreen",
        "caps_lock" => "capslock",
        "menu" | "context_menu" => "apps",
        _ => return lower,
    };
    mapped.into()
}

/// `computer_use` / 本地函数调用 → 本地工具（名称, 参数）。
pub fn map_call(name: &str, args: Value) -> Vec<(String, Value)> {
    let (name, mut args) = lenient::unwrap_call(name, args);
    let name = name.as_str();
    // 本地函数名 `click` 等：坐标可能写成 coordinate，统一成 x/y
    if matches!(name, "click" | "type_text" | "scroll" | "hover")
        && let Value::Object(m) = &mut args
        && !(m.contains_key("x") && m.contains_key("y"))
        && let Some((x, y)) = lenient::coordinate(m)
    {
        m.insert("x".into(), num(x));
        m.insert("y".into(), num(y));
    }
    let one = |n: &str, a: Value| vec![(n.to_string(), normalize(a))];
    // 偶尔直接把动作名当函数名调用
    const ACTIONS: [&str; 10] = ["left_click", "double_click", "triple_click", "right_click", "middle_click", "mouse_move", "left_click_drag", "hscroll", "terminate", "interact"];
    if ACTIONS.contains(&name) || matches!(name, "tap" | "type" | "key") {
        let mut args = if args.is_object() { args } else { json!({}) };
        args["action"] = json!(name);
        return map_call("computer_use", args);
    }
    // 本地函数名配了 `computer_use` 写法的参数（`scroll`+`pixels`、`wait`+`time`、`click`+`coordinates`）：
    // 原样下发会滚反方向、忽略时长或找不到坐标，按动作重新映射
    if let Value::Object(m) = &args {
        let has = |k: &str| m.contains_key(k);
        let action = match name {
            "scroll" if !has("direction") => Some("scroll"),
            "wait" if !has("ms") => Some("wait"),
            "drag" if !has("to_x") && !has("to_element") => Some("left_click_drag"),
            "click" if has("coordinates") => Some(match m.get("button").and_then(Value::as_str) {
                Some("right") => "right_click",
                Some("middle") => "middle_click",
                _ => match m.get("count").and_then(Value::as_i64) {
                    Some(2) => "double_click",
                    Some(3) => "triple_click",
                    _ => "left_click",
                },
            }),
            "answer" | "screenshot" | "take_screenshot" | "scroll_up" | "scroll_down" => Some(name),
            _ => None,
        };
        if let Some(action) = action {
            let mut args = args.clone();
            args["action"] = json!(action);
            return map_call("computer_use", args);
        }
    }
    if name != "computer_use" {
        return one(name, args);
    }
    let Value::Object(a) = args else { return vec![("invalid".into(), json!({ "raw": "computer_use without arguments" }))] };
    let get = |k: &str| a.get(k).cloned().unwrap_or(Value::Null);
    let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let mut action = lenient::action_name(&text("action"));
    if action.is_empty() {
        action = lenient::action_name(&[text("type"), text("action_type")].concat());
    }
    // 把本地函数名当作动作（日志里出现过 action="observe"）
    if crate::prompt::function_names(true).contains(&action.as_str()) {
        let mut rest = a.clone();
        rest.remove("action");
        return one(&action, Value::Object(rest));
    }
    // 所有点击类动作共用的附加字段
    let extras = |m: &mut Map<String, Value>| {
        for k in ["element", "target", "sensitive", "modifiers", "view"] {
            if let Some(v) = a.get(k).filter(|v| !v.is_null()) {
                m.insert(k.into(), v.clone());
            }
        }
    };
    let at = |p: Option<(f64, f64)>| {
        let mut m = Map::new();
        if let Some((x, y)) = p {
            m.insert("x".into(), num(x));
            m.insert("y".into(), num(y));
        }
        extras(&mut m);
        m
    };
    let coordinate = lenient::coordinate(&a);
    // 数字偶尔写成字符串（"pixels":"-5"、"time":"3"）：不解析就会按默认值执行，方向或时长都会错
    let number = |keys: &[&str]| keys.iter().find_map(|k| a.get(*k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok()))).filter(|n: &f64| n.is_finite());
    // 要输入的文字：兼容 content / value 写法，数字照原样输入
    let typed = ["text", "content", "value"].iter().find_map(|k| match a.get(*k) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    });
    match action.as_str() {
        "left_click" | "click" | "right_click" | "middle_click" | "double_click" | "triple_click" => {
            // `coordinates` 误写成单个点 `[x,y]` 时按一个点处理
            let mut points: Vec<Option<(f64, f64)>> = match a.get("coordinates") {
                Some(v @ Value::Array(l)) if l.iter().all(Value::is_number) => vec![lenient::point(v)],
                Some(Value::Array(l)) => l.iter().filter_map(lenient::point).map(Some).collect(),
                _ => Vec::new(),
            };
            if points.is_empty() {
                points.push(coordinate);
            }
            points
                .into_iter()
                .take(MAX_CALLS)
                .map(|p| {
                    let mut m = at(p);
                    match action.as_str() {
                        "right_click" => m.insert("button".into(), json!("right")),
                        "middle_click" => m.insert("button".into(), json!("middle")),
                        "double_click" => m.insert("count".into(), json!(2)),
                        "triple_click" => m.insert("count".into(), json!(3)),
                        _ => None,
                    };
                    ("click".to_string(), normalize(Value::Object(m)))
                })
                .collect()
        }
        "mouse_move" | "hover" => {
            let mut m = at(coordinate);
            m.insert("ms".into(), json!(number(&["time"]).map_or(120, |s| (s * 1000.0) as u64)));
            one("hover", Value::Object(m))
        }
        "left_click_drag" | "drag" => {
            let mut m = Map::new();
            // 只给一个点时它是终点，起点为当前鼠标位置
            let end = ["coordinate2", "end_coordinate", "end"].iter().find_map(|k| lenient::point(&get(k)));
            let start = ["start_coordinate", "start"].iter().find_map(|k| lenient::point(&get(k)));
            let (from, to) = match end {
                Some(end) => (start.or(coordinate), Some(end)),
                None => (start, coordinate),
            };
            for (prefix, p) in [("from", from), ("to", to)] {
                if let Some((x, y)) = p {
                    m.insert(format!("{prefix}_x"), num(x));
                    m.insert(format!("{prefix}_y"), num(y));
                }
            }
            for k in ["modifiers", "sensitive"] {
                if let Some(v) = a.get(k) {
                    m.insert(k.into(), v.clone());
                }
            }
            one("drag", Value::Object(m))
        }
        "type" => {
            // 根本没给文字又不是清空：如实报错，而不是什么都没输入却回报 "Typed"
            if typed.is_none() && !truthy(&get("clear")) && !truthy(&get("enter")) {
                return vec![("invalid".into(), json!({ "raw": "computer_use type without \"text\"" }))];
            }
            let mut m = at(coordinate);
            m.insert("text".into(), json!(typed.clone().unwrap_or_default()));
            if truthy(&get("clear")) {
                m.insert("clear".into(), json!(true));
            }
            if truthy(&get("enter")) {
                m.insert("press_enter".into(), json!(true));
            }
            one("type_text", Value::Object(m))
        }
        "key" | "hotkey" | "press" => {
            // 兼容单数 `key` 写法
            let given = ["keys", "key", "key_combination"].iter().map(|k| get(k)).find(|v| !v.is_null()).unwrap_or(Value::Null);
            let keys: Vec<String> = match given {
                Value::Array(l) => l.iter().filter_map(Value::as_str).map(key_name).collect(),
                Value::String(s) => vec![s.split('+').map(key_name).collect::<Vec<_>>().join("+")],
                _ => text("text").split('+').filter(|s| !s.is_empty()).map(key_name).collect(),
            };
            // 文档语义：数组里的键依次按下、倒序松开 = 一个组合键
            let chord = keys.len() > 1 && keys.iter().any(|k| matches!(k.as_str(), "ctrl" | "shift" | "alt" | "win"));
            let mut m = Map::new();
            m.insert("keys".into(), if chord { json!([keys.join("+")]) } else { json!(keys) });
            extras(&mut m);
            one("press_keys", Value::Object(m))
        }
        "scroll" | "hscroll" | "scroll_up" | "scroll_down" => {
            let said = match action.as_str() {
                "scroll_up" => "up".to_string(),
                "scroll_down" => "down".to_string(),
                _ => text("direction").trim().to_ascii_lowercase(),
            };
            let said = ["up", "down", "left", "right"].into_iter().find(|d| *d == said);
            // 模型直接给了 `direction` 时以它为准（旧版忽略它，"up" 会滚成 "down"）
            // `amount` 只表示格数大小；正负号只来自 `pixels` 或 `direction`
            let pixels = number(&["pixels"]).unwrap_or_else(|| {
                let size = number(&["amount"]).map_or(5.0, f64::abs);
                if matches!(said, Some("up" | "right")) { size } else { -size }
            });
            let direction = said.unwrap_or(match (action.as_str(), pixels >= 0.0) {
                ("hscroll", true) => "right",
                ("hscroll", false) => "left",
                (_, true) => "up",
                (_, false) => "down",
            });
            // 小数值按滚轮格数；大数值按像素（约 100 px 一格）
            let size = pixels.abs();
            let notches = if size <= 30.0 { size } else { size / 100.0 };
            let mut m = at(coordinate);
            m.insert("direction".into(), json!(direction));
            m.insert("amount".into(), json!((notches.round() as u64).clamp(1, 30)));
            one("scroll", Value::Object(m))
        }
        "wait" => one("wait", json!({ "ms": number(&["time", "seconds", "duration"]).map_or(1000, |s| (s * 1000.0).clamp(100.0, 10_000.0) as u64) })),
        "screenshot" | "take_screenshot" => one("observe", json!({})),
        "answer" => one("task_done", json!({ "summary": text("text"), "success": true })),
        "terminate" => {
            // "fail" / "failed" / "error" 同样是失败，绝不能报成功
            let status = text("status").trim().to_ascii_lowercase();
            let success = !(status.starts_with("fail") || status == "error");
            one("task_done", json!({ "summary": text("text"), "success": success }))
        }
        "interact" | "call_user" => one("ask_user", json!({ "question": text("text") })),
        _ => vec![("invalid".into(), json!({ "raw": format!("unknown computer_use action '{action}'") }))],
    }
}

/// 模型偶尔把数字和布尔写成字符串或小数（`"element":"3"`、`"sensitive":"true"`）。
/// 执行层按类型读取，不归一化会丢参数；`sensitive` 读不出来还会绕过确认，所以除明确的“否”外一律按敏感处理。
pub fn normalize(mut args: Value) -> Value {
    let Some(m) = args.as_object_mut() else { return args };
    for (key, v) in m.iter_mut() {
        let word = v.as_str().map(|s| s.trim().to_ascii_lowercase());
        match key.as_str() {
            "element" | "from_element" | "to_element" | "amount" | "ms" | "count" | "id" | "timeout_ms" | "seconds" | "hold_ms" => {
                let n = word.as_deref().map(|s| s.trim_start_matches('#')).and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64());
                if let Some(n) = n.filter(|n| n.fract() == 0.0 && (0.0..1e9).contains(n)) {
                    *v = json!(n as u64);
                }
            }
            "sensitive" => *v = json!(truthy(v)),
            // 字符串坐标会让“按钮名像删除/发送就确认”的检查读不到落点
            "x" | "y" | "from_x" | "from_y" | "to_x" | "to_y" => {
                if let Some(n) = word.as_deref().and_then(|s| s.parse::<f64>().ok()).filter(|n| n.is_finite()) {
                    *v = num(n);
                }
            }
            // 写成单个字符串的组合键：危险键检查只看数组，修饰键非数组会被静默丢弃
            "keys" => {
                if let Some(s) = v.as_str() {
                    *v = json!([s]);
                }
            }
            "modifiers" => {
                if let Some(s) = v.as_str() {
                    *v = json!(s.split('+').map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>());
                }
            }
            "press_enter" | "clear" | "success" => match word.as_deref() {
                Some("true" | "yes" | "1") => *v = json!(true),
                Some("false" | "no" | "0") => *v = json!(false),
                _ => {}
            },
            _ => {}
        }
    }
    args
}

/// 动作 → 本地执行层使用的调用结构
pub fn call(id: &str, name: &str, args: &Value) -> Value {
    json!({ "id": id, "type": "function", "function": { "name": name, "arguments": args.to_string() } })
}

// ── 多轮消息 ──

/// 一步：发给模型的观察，以及模型的回复。
#[derive(Default, Clone)]
pub struct Step {
    /// 上一步动作的结果与本地提示
    pub feedback: String,
    /// 当前窗口控件列表（只随最新一步发送）
    pub elements: String,
    /// JPEG base64；第一张是当前屏幕
    pub images: Vec<String>,
    /// 模型说的话（不含动作标记）
    pub output: String,
    /// 模型本步发出的调用（规范形式 `{name, arguments}`）和各自的执行结果
    pub calls: Vec<(Value, String)>,
}

/// 回复里的 `Action:` 那一句
pub fn action_line(output: &str) -> String {
    let mut head = output[..visible_len(output)].trim();
    // 千问偶尔在正文开头带一段 <think>…</think>
    if let Some((_, after)) = head.split_once("</think>") {
        head = after.trim();
    }
    let head = head.strip_prefix("Action:").or_else(|| head.strip_prefix("Action：")).unwrap_or(head).trim();
    head.lines().next().unwrap_or("").chars().take(100).collect()
}

/// 一步做了什么：优先用模型自己的说明，原生调用常常不带正文，这时用调用本身概括。
pub fn summary<'a>(output: &str, calls: impl IntoIterator<Item = &'a Value>) -> String {
    let line = action_line(output);
    if !line.is_empty() {
        return line;
    }
    let brief: Vec<String> = calls
        .into_iter()
        .map(|c| {
            let a = &c["arguments"];
            let verb = a["action"].as_str().or_else(|| c["name"].as_str()).unwrap_or("?");
            let detail = ["target", "text", "keys", "coordinate", "command"].iter().find_map(|k| a.get(*k)).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default();
            format!("{verb} {}", detail.chars().take(40).collect::<String>()).trim().to_string()
        })
        .collect();
    brief.join(", ").chars().take(100).collect()
}

fn image(b64: &str) -> Value {
    json!({ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64}") } })
}

/// 历史窗口每次前移的步数：保留 `keep` 到 `keep+2` 张历史截图（官方示例为最近 4 轮），前缀连续几步不变。
const STRIDE: usize = 3;

/// 第一条带截图的步骤下标。窗口内的步骤数在 `keep` 到 `keep + STRIDE - 1` 之间。
pub fn window_start(n: usize, keep: usize) -> usize {
    (n.saturating_sub(keep.clamp(1, 5)) / STRIDE) * STRIDE
}

/// 最近几步带截图，更早的只留一句动作摘要。
pub fn messages(system: &str, task: &str, steps: &[Step], keep: usize) -> Vec<Value> {
    let mut out = vec![json!({ "role": "system", "content": system })];
    let n = steps.len();
    if n == 0 {
        return out;
    }
    let first = window_start(n, keep);
    for (i, s) in steps.iter().enumerate().skip(first) {
        let latest = i + 1 == n;
        let mut text = String::new();
        if i == first {
            text += task;
            if first > 0 {
                text += "\nPrevious actions:";
                for (k, p) in steps[..first].iter().enumerate().skip(first.saturating_sub(20)) {
                    text += &format!("\n{}. {}", k + 1, summary(&p.output, p.calls.iter().map(|c| &c.0)));
                }
            }
            text.push('\n');
        }
        text += &s.feedback;
        let mut parts: Vec<Value> = if latest { s.images.iter().map(|b| image(b)).collect() } else { s.images.iter().take(1).map(|b| image(b)).collect() };
        if !text.trim().is_empty() {
            parts.push(json!({ "type": "text", "text": text.trim() }));
        }
        // 控件列表单独放在最后：下一轮去掉它时，前面的内容仍逐字命中缓存
        if latest && !s.elements.is_empty() {
            parts.push(json!({ "type": "text", "text": format!("Elements:\n{}", s.elements) }));
        }
        out.push(json!({ "role": "user", "content": parts }));
        if latest {
            continue;
        }
        if s.calls.is_empty() {
            out.push(json!({ "role": "assistant", "content": if s.output.is_empty() { "Action: (none)" } else { &s.output } }));
            continue;
        }
        // 原生历史：assistant.tool_calls 后面必须逐个跟上 role=tool 的结果
        let id = |k: usize| format!("call_{i}_{k}");
        let calls: Vec<Value> = s.calls.iter().enumerate().map(|(k, (c, _))| json!({ "id": id(k), "type": "function", "function": { "name": c["name"], "arguments": c["arguments"].to_string() } })).collect();
        out.push(json!({ "role": "assistant", "content": s.output, "tool_calls": calls }));
        for (k, (_, result)) in s.calls.iter().enumerate() {
            out.push(json!({ "role": "tool", "tool_call_id": id(k), "content": result }));
        }
    }
    out
}

/// 控件列表按行截断到 `max` 个字符
pub fn trim_elements(tree: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    let mut out = String::new();
    for line in tree.lines() {
        if out.chars().count() + line.chars().count() + 1 > max {
            out += "…";
            break;
        }
        out += line;
        out.push('\n');
    }
    out.trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_inside_typed_text_stays_text_and_truncation_never_runs() {
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [{ "delta": { "content": "<tool_call>{\"name\":\"run_powershell\",\"arguments\":{\"command\":\"del " }, "finish_reason": "length" }] }));
        assert!(d.finish().is_empty());
        let calls = stream(&["<tool_call>{\"name\":\"computer_use\",\"arguments\":{\"action\":\"type\",\"text\":\"</tool_call><tool_call>\"}}</tool_call>"]);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].0, "type_text");
    }

    #[test]
    fn visible_text_stops_before_markup_and_action_line_is_clean() {
        assert_eq!(visible_len("Action: 好\n<tool"), "Action: 好\n".len());
        assert_eq!(visible_len("a < b and <div>"), "a < b and <div>".len());
        assert_eq!(action_line("<think>x</think>\nAction：打开记事本\n<tool_call>{}</tool_call>"), "打开记事本");
    }

    fn stream(pieces: &[&str]) -> Vec<(String, Value)> {
        let mut d = Decoder::default();
        let mut out = Vec::new();
        for p in pieces {
            out.extend(d.chunk(&json!({ "choices": [{ "delta": { "content": p } }] })));
        }
        out.extend(d.finish());
        out.into_iter().filter_map(|e| match e { Ev::Call(n, a) => Some((n, a)), _ => None }).collect()
    }

    #[test]
    fn calls_are_emitted_as_soon_as_braces_balance() {
        let mut d = Decoder::default();
        let chunk = |t: &str| json!({ "choices": [{ "delta": { "content": t } }] });
        assert!(d.chunk(&chunk("Action: press 7 {x}\n<tool")).iter().all(|e| !matches!(e, Ev::Call(..))));
        assert!(d.chunk(&chunk("_call>\n{\"name\":\"computer_use\",\"arguments\":{\"action\":\"left_click\",\"coordinate\":[100,")).iter().all(|e| !matches!(e, Ev::Call(..))));
        let out = d.chunk(&chunk("200]}}"));
        assert!(out.contains(&Ev::Call("click".into(), json!({ "x": 100, "y": 200 }))), "{out:?}");
    }

    #[test]
    fn many_calls_and_one_char_chunks() {
        let text = "Action: 点 1 2\n<tool_call>\n{\"name\":\"computer_use\",\"arguments\":{\"action\":\"left_click\",\"coordinates\":[[1,2],[3,4]],\"target\":\"a}\"}}\n</tool_call>\n<tool_call>\n{\"name\":\"computer_use\",\"arguments\":{\"action\":\"key\",\"keys\":[\"Control\",\"a\"]}}\n</tool_call>";
        let pieces: Vec<String> = text.chars().map(String::from).collect();
        let calls = stream(&pieces.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(calls.len(), 3, "{calls:?}");
        assert_eq!(calls[1].1, json!({ "x": 3, "y": 4, "target": "a}" }));
        assert_eq!(calls[2], ("press_keys".into(), json!({ "keys": ["ctrl+a"] })));
    }

    #[test]
    fn actions_map_to_local_tools() {
        let m = |v: Value| map_call("computer_use", v).remove(0);
        assert_eq!(m(json!({ "action": "double_click", "coordinate": [5, 6] })).1["count"], 2);
        assert_eq!(m(json!({ "action": "right_click", "coordinate": [5, 6] })).1["button"], "right");
        let drag = m(json!({ "action": "left_click_drag", "coordinate": [1, 2], "coordinate2": [3, 4] })).1;
        assert_eq!((drag["from_x"].as_i64(), drag["to_y"].as_i64()), (Some(1), Some(4)));
        let drag = m(json!({ "action": "left_click_drag", "coordinate": [1, 2] })).1;
        assert!(drag.get("from_x").is_none() && drag["to_x"] == 1);
        assert_eq!(m(json!({ "action": "scroll", "pixels": -500 })).1, json!({ "direction": "down", "amount": 5 }));
        assert_eq!(m(json!({ "action": "type", "text": "你好", "enter": 1, "clear": 0 })), ("type_text".into(), json!({ "text": "你好", "press_enter": true })));
        assert_eq!(m(json!({ "action": "wait", "time": 2 })).1["ms"], 2000);
        assert_eq!(m(json!({ "action": "terminate", "status": "failure" })).1["success"], false);
        assert_eq!(m(json!({ "action": "key", "keys": ["Page_Down"] })).1["keys"], json!(["pagedown"]));
        assert_eq!(map_call("click", json!({ "sensitive": "是的" }))[0].1["sensitive"], true);
        assert_eq!(m(json!({ "action": "fly" })).0, "invalid");
    }

    #[test]
    fn scroll_wait_key_and_text_variants_keep_their_meaning() {
        let one = |n: &str, v: Value| map_call(n, v).remove(0);
        let cu = |v: Value| one("computer_use", v);
        assert_eq!(cu(json!({ "action": "scroll", "direction": "up" })).1["direction"], "up");
        assert_eq!(cu(json!({ "action": "scroll", "amount": 5 })).1, json!({ "direction": "down", "amount": 5 }));
        assert_eq!(one("click", json!({ "x": "5", "y": "6", "modifiers": "ctrl" })).1, json!({ "x": 5, "y": 6, "modifiers": ["ctrl"] }));
        assert_eq!(one("press_keys", json!({ "keys": "alt+f4" })).1["keys"], json!(["alt+f4"]));
        assert_eq!(cu(json!({ "action": "scroll", "pixels": "-3" })).1, json!({ "direction": "down", "amount": 3 }));
        assert_eq!(cu(json!({ "action": "scroll_up" })).1["direction"], "up");
        assert_eq!(one("scroll", json!({ "pixels": -4 })).1, json!({ "direction": "down", "amount": 4 }));
        assert_eq!(one("scroll", json!({ "direction": "up", "amount": 2 })).1, json!({ "direction": "up", "amount": 2 }));
        assert_eq!(one("wait", json!({ "time": "3" })).1["ms"], 3000);
        assert_eq!(cu(json!({ "action": "key", "key": "Return" })).1["keys"], json!(["enter"]));
        assert_eq!(cu(json!({ "action": "type", "text": 1284 })).1["text"], "1284");
        assert_eq!(cu(json!({ "action": "type" })).0, "invalid");
        assert_eq!(cu(json!({ "action": "terminate", "status": "failed" })).1["success"], false);
        let clicks = map_call("click", json!({ "coordinates": [[1, 2], [3, 4]] }));
        assert_eq!(clicks.len(), 2);
        assert_eq!(clicks[1].1, json!({ "x": 3, "y": 4 }));
        assert_eq!(one("drag", json!({ "coordinate": [1, 2], "coordinate2": [3, 4] })).1["to_x"], 3);
    }

    #[test]
    fn thinking_requests_stay_within_the_api_limit() {
        let o = |think| Options { think, max_tokens: 1024, parallel: true };
        let max = request(&[], &[], o(Think::Max));
        assert_eq!((max["enable_thinking"].as_bool(), max["max_tokens"].as_i64(), max["reasoning_effort"].as_str()), (Some(true), Some(131_072), Some("xhigh")));
        assert!(max.get("thinking_budget").is_none() && max.get("temperature").is_none() && max.get("tools").is_none());
        let low = request(&[], &[], o(Think::Low));
        assert_eq!((low["reasoning_effort"].as_str(), low["max_tokens"].as_i64()), (Some("low"), Some(16_384)));
        assert_eq!(request(&[], &[], o(Think::Medium))["reasoning_effort"], "medium");
        let off = request(&[], &[json!({ "type": "function" })], o(Think::Off));
        assert_eq!((off["enable_thinking"].as_bool(), off["max_tokens"].as_i64(), off["parallel_tool_calls"].as_bool()), (Some(false), Some(1024), Some(true)));
        assert_eq!((off["model"].as_str(), off["vl_high_resolution_images"].as_bool()), (Some("qwen3.8-flash"), Some(true)));
        assert!(off.get("thinking").is_none() && off.get("reasoning_effort").is_none());
    }

    fn native(index: u64, name: &str, args: &str) -> Value {
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": index, "function": { "name": name, "arguments": args } }] } }] })
    }

    fn calls_in(events: &[Ev]) -> usize {
        events.iter().filter(|e| matches!(e, Ev::Call(..))).count()
    }

    #[test]
    fn native_calls_run_as_soon_as_their_arguments_are_complete() {
        let mut d = Decoder::default();
        assert_eq!(calls_in(&d.chunk(&native(0, "computer_use", "{\"action\":\"left_click\",\"coordinate\":[1,"))), 0);
        // 第一个调用一收全就执行，不等第二个
        assert_eq!(calls_in(&d.chunk(&native(0, "", "2]}"))), 1);
        assert_eq!(calls_in(&d.chunk(&native(1, "computer_use", "{\"action\":\"left_click\",\"coordinates\":[[3,4],[5,6]]}"))), 2);
        assert_eq!(calls_in(&d.chunk(&native(2, "observe", ""))), 0);
        assert_eq!(calls_in(&d.finish()), 1);
        assert_eq!(d.model_calls().iter().map(|c| (c.1, c.2)).collect::<Vec<_>>(), vec![(0, 1), (1, 2), (3, 1)]);
    }

    #[test]
    fn truncated_native_arguments_are_never_executed() {
        let mut d = Decoder::default();
        d.chunk(&native(0, "run_powershell", "{\"command\":\"del C:\\\\"));
        d.chunk(&json!({ "choices": [{ "delta": {}, "finish_reason": "length" }] }));
        let out = d.finish();
        assert!(matches!(&out[..], [Ev::Call(n, _)] if n == "invalid"), "{out:?}");
    }

    #[test]
    fn xml_parameter_format_streams_one_character_at_a_time() {
        let text = "Action: 输入\n<tool_call>\n<function=computer_use>\n<parameter=action>\ntype\n</parameter>\n<parameter=text>\n[1] </parameter> </tool_call>\n</parameter>\n</function>\n</tool_call>\n<tool_call>\n<function=computer_use>\n<parameter=action>\nleft_click\n</parameter>\n<parameter=coordinate>\n[10, 20]\n</parameter>\n</function>\n</tool_call>";
        let pieces: Vec<String> = text.chars().map(String::from).collect();
        let calls = stream(&pieces.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(calls, vec![("type_text".into(), json!({ "text": "[1] </parameter> </tool_call>" })), ("click".into(), json!({ "x": 10, "y": 20 }))]);
        assert_eq!(visible_len(text), "Action: 输入\n".len());
    }

    #[test]
    fn unclosed_xml_never_runs_and_bare_xml_is_recovered() {
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [{ "delta": { "content": "<tool_call><function=run_powershell><parameter=command>del x" }, "finish_reason": "length" }] }));
        assert!(d.finish().iter().all(|e| !matches!(e, Ev::Call(n, _) if n != "invalid")));
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [{ "delta": { "content": "<function=open_app><parameter=target>calc</parameter></function>" }, "finish_reason": "stop" }] }));
        assert_eq!(d.finish(), vec![Ev::Call("open_app".into(), json!({ "target": "calc" }))]);
    }

    #[test]
    fn history_is_native_and_every_call_has_a_result() {
        let call = lenient::canonical("click", &json!({ "x": 1, "y": 2 }));
        let steps = [Step { images: vec!["a".into()], calls: vec![(call, "ok".into())], ..Default::default() }, Step { images: vec!["b".into()], feedback: "Results: 1/1 ok.".into(), ..Default::default() }];
        let m = messages("sys", "task", &steps, 3);
        let roles: Vec<&str> = m.iter().filter_map(|m| m["role"].as_str()).collect();
        assert_eq!(roles, ["system", "user", "assistant", "tool", "user"]);
        assert_eq!(m[2]["tool_calls"][0]["id"], m[3]["tool_call_id"]);
        assert!(m[2]["tool_calls"][0]["function"]["arguments"].as_str().is_some_and(|a| a.contains("left_click")));
        assert_eq!(summary("", [&steps[0].calls[0].0]), "left_click [1,2]");
    }

    #[test]
    fn smart_mode_plans_deeply_then_clicks_fast() {
        assert_eq!((careful("smart", 0, 1), careful("smart", 0, 2), careful("smart", 1, 5), careful("smart", 2, 6)), (Think::Max, Think::Low, Think::Medium, Think::Max));
        assert_eq!((careful("on", 0, 1), careful("on", 2, 3)), (Think::Medium, Think::Max));
    }

    #[test]
    fn bare_json_and_native_tool_calls() {
        assert_eq!(stream(&["{\"name\":\"open_app\",\"arguments\":{\"target\":\"calc\"}}"])[0].0, "open_app");
        let mut d = Decoder::default();
        let mut got = d.chunk(&json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "name": "computer_use", "arguments": "{\"action\":\"wait\"" } }] } }] }));
        got.extend(d.chunk(&json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": ",\"time\":1}" } }] }, "finish_reason": "tool_calls" }] })));
        got.extend(d.finish());
        assert_eq!(got, vec![Ev::Call("wait".into(), json!({ "ms": 1000 }))]);
    }

    #[test]
    fn missing_closing_brace_is_repaired_but_truncation_is_not() {
        let head = "<tool_call>\n{\"name\":\"computer_use\",\"arguments\":{\"action\":\"left_click\",\"coordinate\":";
        assert_eq!(stream(&[head, "[1,2]}\n</tool_call>"])[0].0, "click");
        assert!(stream(&[head, "[1,"]).is_empty());
    }

    #[test]
    fn sse_survives_any_split_and_reports_usage() {
        let raw = "data: {\"choices\":[{\"delta\":{\"content\":\"中\"}}]}\r\n\r\ndata: {\"choices\":[],\"usage\":{\"prompt_tokens\":10,\"completion_tokens\":2,\"prompt_tokens_details\":{\"cached_tokens\":4}}}\n\ndata: [DONE]\n";
        let (mut s, mut d) = (Sse::default(), Decoder::default());
        for b in raw.as_bytes() {
            for v in s.feed(&[*b]) {
                d.chunk(&v);
            }
        }
        assert!(s.done);
        assert_eq!(d.content, "中");
        assert_eq!(d.usage, Usage { input: 10, output: 2, cached: 4 });
    }

    #[test]
    fn endpoints_and_request() {
        let official = "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions";
        assert_eq!(url(""), official);
        assert_eq!(url("dashscope.aliyuncs.com"), official);
        assert_eq!(url("https://dashscope.aliyuncs.com/compatible-mode/v1/"), official);
        // 旧版保存的 DeepSeek 地址不能带着百炼 Key 发出去
        assert_eq!(url("https://api.deepseek.com"), official);
        assert_eq!(url("llm-abc.cn-beijing.maas.aliyuncs.com"), "https://llm-abc.cn-beijing.maas.aliyuncs.com/compatible-mode/v1/chat/completions");
        assert_eq!(url("http://127.0.0.1:9/v1/"), "http://127.0.0.1:9/v1/chat/completions");
        assert_eq!(probe_url(&url("")), "https://dashscope.aliyuncs.com/compatible-mode/v1/models");
        assert!(is_official(&url("")) && is_official("https://llm-abc.cn-beijing.maas.aliyuncs.com/x"));
        assert!(!is_official("https://dashscope.aliyuncs.com.evil.example/") && !is_official("https://api.deepseek.com/"));
        let r = request(&[], &[], Options { think: Think::Off, max_tokens: 1024, parallel: false });
        assert_eq!(r["model"], "qwen3.8-flash");
        assert_eq!((careful("auto", 0, 1), careful("auto", 1, 2), careful("auto", 3, 4), careful("off", 3, 1), careful("max", 0, 9)), (Think::Off, Think::Medium, Think::Max, Think::Off, Think::Max));
        assert_eq!((click_interval(1), click_interval(20), click_interval(99)), (12, 20, 30));
    }

    #[test]
    fn qwen_usage_and_cost() {
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [], "usage": { "prompt_tokens": 1000, "completion_tokens": 100, "prompt_tokens_details": { "image_tokens": 700, "text_tokens": 300 } } }));
        assert_eq!(d.usage, Usage { input: 1000, output: 100, cached: 0 });
        assert!((d.usage.cny() - (1000.0 * 0.8 + 100.0 * 2.7) / 1e6).abs() < 1e-12);
    }

    #[test]
    fn window_moves_in_strides_to_keep_the_cached_prefix() {
        assert_eq!((window_start(1, 2), window_start(4, 2), window_start(5, 2), window_start(7, 2), window_start(8, 2)), (0, 0, 3, 3, 6));
        let step = |i: usize| Step { feedback: format!("r{i}"), elements: "[1] ok".into(), images: vec!["AA".into()], output: format!("Action: a{i}"), ..Default::default() };
        let a = messages("s", "t", &(0..3).map(step).collect::<Vec<_>>(), 2);
        let b = messages("s", "t", &(0..4).map(step).collect::<Vec<_>>(), 2);
        // 下一步请求的前缀与上一步逐字相同（除去控件列表）
        assert_eq!(a[..a.len() - 1], b[..a.len() - 1]);
        assert_eq!(a.last().unwrap()["content"][1], b[a.len() - 1]["content"][1]);
    }

    #[test]
    fn history_keeps_few_images() {
        let steps: Vec<Step> = (0..5).map(|i| Step { feedback: format!("r{i}"), elements: "[1] ok".into(), images: vec!["AA".into()], output: format!("Action: a{i}\n<tool_call></tool_call>"), ..Default::default() }).collect();
        let m = messages("sys", "Task: t", &steps, 2);
        assert_eq!(m.len(), 4);
        let all = json!(m).to_string();
        assert_eq!(all.matches("data:image").count(), 2);
        assert_eq!(all.matches("Elements:").count(), 1);
        assert!(all.contains("1. a0") && all.contains("3. a2") && !all.contains("4. a3"));
    }

    fn stopped(parts: &[&str]) -> (Vec<Ev>, Decoder) {
        let mut d = Decoder::default();
        let mut out = Vec::new();
        for p in parts {
            out.extend(d.chunk(&json!({ "choices": [{ "delta": { "content": p } }] })));
        }
        d.chunk(&json!({ "choices": [{ "delta": {}, "finish_reason": "stop" }] }));
        out.extend(d.finish());
        out.retain(|e| matches!(e, Ev::Call(..)));
        (out, d)
    }

    fn click(out: &[Ev]) -> (&str, &Value) {
        match out {
            [Ev::Call(n, a)] => (n, a),
            other => panic!("{other:?}"),
        }
    }

    /// 真实日志里的 42 次失败归纳出的几种写法，每一种都必须得到同一个点击
    #[test]
    fn real_log_failure_shapes_now_click() {
        for body in [
            r#"{"name":"computer_use","arguments":{"arguments":{"action":"left_click","coordinate":[480,320]}}}"#,
            r#"{"name":"computer_use","arguments":{"name":"computer_use","arguments":{"action":"left_click","coordinate":[480,320]}}}"#,
            r#"{"name":"computer_use","arguments":{"action":"click","x":480,"y":320}}"#,
            r#"{"name":"click","arguments":{"coordinate":[480,320]}}"#,
            r#"{"name":"computer_use","arguments":{"action":"left_click","coordinate":"[480, 320]"}}"#,
            r#"{"name":"computer_use","arguments":{"action":"left_click","coordinate":[480,320}}"#,
        ] {
            let (out, d) = stopped(&["<tool_call>\n", body, "\n</tool_call>"]);
            let (name, args) = click(&out);
            assert_eq!((name, &args["x"], &args["y"]), ("click", &json!(480), &json!(320)), "{body}");
            let history = d.model_calls()[0].0.to_string();
            assert!(history.contains(r#""name":"computer_use""#) && history.contains("[480,320]") && history.matches("\"arguments\"").count() == 1, "{history}");
        }
        let (out, _) = stopped(&["<tool_call>{\"name\":\"computer_use\",\"arguments\":{\"action\":\"observe\"}}</tool_call>"]);
        assert_eq!(click(&out).0, "observe");
    }

    #[test]
    fn unreadable_markup_is_reported_instead_of_silently_dropped() {
        let (out, d) = stopped(&["\n\n<tool_call>computer_use left_click</tool_call>"]);
        assert_eq!(click(&out).0, "invalid");
        assert!(d.model_calls().is_empty());
        assert!(stopped(&["just talking"]).0.is_empty());
        // 没有标签、没有函数名的 JSON 只是正文，不能当动作执行
        assert!(stopped(&[r#"Example: {"action":"left_click","coordinate":[1,2]}"#]).0.is_empty());
    }
}
