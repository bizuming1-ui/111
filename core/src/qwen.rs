//! 千问 GUI-Plus（gui-plus-2026-02-26）协议层：请求体、SSE 流、`<tool_call>` 增量解析、动作映射、多轮消息。
//! 纯逻辑、无系统调用——Windows 程序与浏览器模拟器（WASM）编译的是同一份代码。
//! 接口文档：https://help.aliyun.com/zh/model-studio/gui-automation （仅华北 2（北京）地域）
use serde_json::{Map, Value, json};

pub const MODEL: &str = "gui-plus-2026-02-26";
/// 北京站公共域名
pub const HOST: &str = "dashscope.aliyuncs.com";
/// 一次回复最多执行的动作数（防止模型复读）
pub const MAX_CALLS: usize = 24;
/// 连点间隔范围（毫秒）
pub const CLICK_INTERVAL: (u64, u64) = (12, 30);
/// 单价：元 / 百万 Token（输入, 输出）
pub const PRICE: (f64, f64) = (1.5, 4.5);

pub fn click_interval(ms: i64) -> u64 {
    (ms.max(0) as u64).clamp(CLICK_INTERVAL.0, CLICK_INTERVAL.1)
}

// ── 接口地址 ──

/// `custom` 留空时按业务空间 ID 选北京专属域名，否则用公共域名。
/// 也可直接填主机名、`https://…/compatible-mode/v1` 或完整的 `…/chat/completions`。
pub fn url(custom: &str, workspace: &str) -> String {
    let custom = custom.trim().trim_end_matches('/');
    let workspace = workspace.trim();
    let base = if custom.is_empty() {
        if workspace.is_empty() { format!("https://{HOST}") } else { format!("https://{workspace}.cn-beijing.maas.aliyuncs.com") }
    } else if custom.contains("://") {
        custom.into()
    } else {
        format!("https://{custom}")
    };
    let rest = base.split_once("://").map_or("", |x| x.1);
    if base.ends_with("/chat/completions") {
        base
    } else if !rest.contains('/') {
        format!("{base}/compatible-mode/v1/chat/completions")
    } else {
        format!("{base}/chat/completions")
    }
}

/// 同一主机的模型列表地址：用来实测线路往返并预热连接（不消耗 Token、不发送屏幕）。
pub fn probe_url(chat: &str) -> String {
    format!("{}/models", chat.strip_suffix("/chat/completions").unwrap_or(chat))
}

/// 是否为阿里云官方主机（决定是否做线路择优）。只看主机名。
pub fn is_dashscope(url: &str) -> bool {
    let host = url.split_once("://").map_or("", |x| x.1).split(['/', '?', '#']).next().unwrap_or("");
    host.split(':').next().unwrap_or("").ends_with(".aliyuncs.com")
}

/// 线路实测择优。输入为热连接往返毫秒（`None` = 不通）；返回是否换用后者。差距在 15 ms 内不换。
pub fn prefer_direct(system: Option<u64>, direct: Option<u64>) -> bool {
    match (system, direct) {
        (Some(s), Some(d)) => d + 15 < s,
        (None, Some(_)) => true,
        _ => false,
    }
}

/// 本步是否开启思考模式：`on` 每步都想；`auto` 只在上一步失败、没反应或打转时；`off` 从不。
pub fn careful(mode: &str, trouble: bool) -> bool {
    mode == "on" || (mode != "off" && trouble)
}

// ── 请求 ──
#[derive(Clone, Copy)]
pub struct Options {
    pub thinking: bool,
    pub max_tokens: i64,
    pub hi_res: bool,
}

pub fn request(messages: &[Value], o: Options) -> Value {
    json!({
        "model": MODEL,
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true },
        "enable_thinking": o.thinking,
        "vl_high_resolution_images": o.hi_res,
        "max_tokens": if o.thinking { o.max_tokens.max(2048) } else { o.max_tokens },
        "temperature": 0.01,
        // 接口默认 1.5：连续点击时重复出现的坐标与格式会被惩罚而写错，必须关掉
        "presence_penalty": 0
    })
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
    /// 按标价估算（元）；缓存命中按原价计，实际账单只会更低
    pub fn yuan(&self) -> f64 {
        (self.input as f64 * PRICE.0 + self.output as f64 * PRICE.1) / 1e6
    }
}

/// 本轮结果
#[derive(Default)]
pub struct Reply {
    pub content: String,
    pub reasoning_chars: usize,
    pub calls: Vec<Value>,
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
    /// 接口若以原生 `tool_calls` 返回：按序号拼接 (名称, 参数)
    native: Vec<(String, String)>,
    emitted: usize,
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
                cached: u.get("prompt_tokens_details").map_or(0, |d| n(&d["cached_tokens"])),
            };
        }
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(t) = delta["reasoning_content"].as_str().filter(|t| !t.is_empty()) {
            out.push(Ev::Reasoning(t.into()));
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            self.content.push_str(t);
            out.push(Ev::Text(t.into()));
            for raw in self.scan.feed(t) {
                self.emit_raw(&raw, &mut out);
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
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = f.into();
        }
        out
    }

    fn emit_raw(&mut self, raw: &str, out: &mut Vec<Ev>) {
        let calls = match serde_json::from_str::<Value>(raw).ok().and_then(named) {
            Some((name, args)) => map_call(&name, args),
            None => vec![("invalid".into(), json!({ "raw": raw }))],
        };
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
        {
            self.emit_raw(&raw, &mut out);
        }
        for (name, args) in std::mem::take(&mut self.native) {
            let v = serde_json::from_str::<Value>(if args.trim().is_empty() { "{}" } else { &args }).unwrap_or(Value::Null);
            for (n, a) in map_call(&name, v) {
                self.emitted += 1;
                out.push(Ev::Call(n, a));
            }
        }
        if self.emitted == 0
            && !self.content.contains("<tool_call>")
            && let (Some(a), Some(b)) = (self.content.find('{'), self.content.rfind('}'))
            && a < b
            && let Some((name, args)) = serde_json::from_str::<Value>(&self.content[a..=b]).ok().and_then(named)
        {
            for (n, a) in map_call(&name, args) {
                out.push(Ev::Call(n, a));
            }
        }
        out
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

    fn feed(&mut self, delta: &str) -> Vec<String> {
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
                    out.push(self.buf[self.start..=i].to_string());
                }
            } else if b == b'<' && self.depth == 0 {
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
    let name = m.get("name")?.as_str()?.to_string();
    let args = match m.remove("arguments") {
        Some(Value::String(s)) => serde_json::from_str(&s).ok()?,
        Some(v) => v,
        None => json!({}),
    };
    Some((name, args))
}

// ── 动作映射 ──

fn point(v: &Value) -> Option<(f64, f64)> {
    let n = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok());
    let a = v.as_array()?;
    Some((n(a.first()?)?, n(a.get(1)?)?))
}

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

/// GUI-Plus 的 `computer_use` / 本地函数调用 → 本地工具（名称, 参数）。
pub fn map_call(name: &str, args: Value) -> Vec<(String, Value)> {
    let one = |n: &str, a: Value| vec![(n.to_string(), normalize(a))];
    if name != "computer_use" {
        return one(name, args);
    }
    let Value::Object(a) = args else { return vec![("invalid".into(), json!({ "raw": "computer_use without arguments" }))] };
    let get = |k: &str| a.get(k).cloned().unwrap_or(Value::Null);
    let text = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let action = text("action").to_ascii_lowercase();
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
    let coordinate = point(&get("coordinate"));
    match action.as_str() {
        "left_click" | "click" | "right_click" | "middle_click" | "double_click" | "triple_click" => {
            let mut points: Vec<Option<(f64, f64)>> = a.get("coordinates").and_then(Value::as_array).map(|l| l.iter().filter_map(point).map(Some).collect()).unwrap_or_default();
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
            m.insert("ms".into(), json!(get("time").as_f64().map_or(120, |s| (s * 1000.0) as u64)));
            one("hover", Value::Object(m))
        }
        "left_click_drag" | "drag" => {
            let mut m = Map::new();
            // 只给一个点时它是终点，起点为当前鼠标位置
            let (from, to) = match point(&get("coordinate2")) {
                Some(end) => (coordinate, Some(end)),
                None => (point(&get("start_coordinate")), coordinate),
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
            let mut m = at(coordinate);
            m.insert("text".into(), json!(text("text")));
            if truthy(&get("clear")) {
                m.insert("clear".into(), json!(true));
            }
            if truthy(&get("enter")) {
                m.insert("press_enter".into(), json!(true));
            }
            one("type_text", Value::Object(m))
        }
        "key" | "hotkey" | "press" => {
            let keys: Vec<String> = match get("keys") {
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
        "scroll" | "hscroll" => {
            let pixels = get("pixels").as_f64().unwrap_or(-5.0);
            let direction = match (action.as_str(), pixels >= 0.0) {
                ("scroll", true) => "up",
                ("scroll", false) => "down",
                (_, true) => "right",
                (_, false) => "left",
            };
            // 小数值按滚轮格数；大数值按像素（约 100 px 一格）
            let size = pixels.abs();
            let notches = if size <= 30.0 { size } else { size / 100.0 };
            let mut m = at(coordinate);
            m.insert("direction".into(), json!(direction));
            m.insert("amount".into(), json!((notches.round() as u64).clamp(1, 30)));
            one("scroll", Value::Object(m))
        }
        "wait" => one("wait", json!({ "ms": get("time").as_f64().map_or(1000, |s| (s * 1000.0).clamp(100.0, 10_000.0) as u64) })),
        "screenshot" | "take_screenshot" => one("observe", json!({})),
        "answer" => one("task_done", json!({ "summary": text("text"), "success": true })),
        "terminate" => {
            let success = !text("status").eq_ignore_ascii_case("failure");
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
    /// 模型原样输出
    pub output: String,
}

/// 回复里的 `Action:` 那一句
pub fn action_line(output: &str) -> String {
    let head = output.split("<tool_call>").next().unwrap_or("").trim();
    let head = head.strip_prefix("Action:").unwrap_or(head).trim();
    head.lines().next().unwrap_or("").chars().take(100).collect()
}

fn image(b64: &str) -> Value {
    json!({ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64}") } })
}

/// 官方推荐的组织方式：最近 `keep` 步带截图，更早的只留一句动作摘要。
pub fn messages(system: &str, task: &str, steps: &[Step], keep: usize) -> Vec<Value> {
    let mut out = vec![json!({ "role": "system", "content": system })];
    let n = steps.len();
    if n == 0 {
        return out;
    }
    let first = n - keep.clamp(1, 5).min(n);
    for (i, s) in steps.iter().enumerate().skip(first) {
        let latest = i + 1 == n;
        let mut text = String::new();
        if i == first {
            text += task;
            if first > 0 {
                text += "\nPrevious actions:";
                for (k, p) in steps[..first].iter().enumerate().skip(first.saturating_sub(20)) {
                    text += &format!("\n{}. {}", k + 1, action_line(&p.output));
                }
            }
            text.push('\n');
        }
        text += &s.feedback;
        if latest && !s.elements.is_empty() {
            text += "\nElements:\n";
            text += &s.elements;
        }
        let mut parts: Vec<Value> = if latest { s.images.iter().map(|b| image(b)).collect() } else { s.images.iter().take(1).map(|b| image(b)).collect() };
        if !text.trim().is_empty() {
            parts.push(json!({ "type": "text", "text": text.trim() }));
        }
        out.push(json!({ "role": "user", "content": parts }));
        if !latest {
            out.push(json!({ "role": "assistant", "content": if s.output.is_empty() { "Action: (none)" } else { &s.output } }));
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
    fn bare_json_and_native_tool_calls() {
        assert_eq!(stream(&["{\"name\":\"open_app\",\"arguments\":{\"target\":\"calc\"}}"])[0].0, "open_app");
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "name": "computer_use", "arguments": "{\"action\":\"wait\"" } }] } }] }));
        d.chunk(&json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": ",\"time\":1}" } }] }, "finish_reason": "tool_calls" }] }));
        assert_eq!(d.finish(), vec![Ev::Call("wait".into(), json!({ "ms": 1000 }))]);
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
        assert_eq!(url("", ""), "https://dashscope.aliyuncs.com/compatible-mode/v1/chat/completions");
        assert_eq!(url("", "ws-1"), "https://ws-1.cn-beijing.maas.aliyuncs.com/compatible-mode/v1/chat/completions");
        assert_eq!(url("http://127.0.0.1:9/v1/", "x"), "http://127.0.0.1:9/v1/chat/completions");
        assert_eq!(probe_url(&url("", "")), "https://dashscope.aliyuncs.com/compatible-mode/v1/models");
        assert!(is_dashscope(&url("", "w")) && !is_dashscope("https://aliyuncs.com.evil.example/"));
        let r = request(&[], Options { thinking: false, max_tokens: 1024, hi_res: false });
        assert_eq!((r["model"].as_str(), r["presence_penalty"].as_i64(), r["enable_thinking"].as_bool()), (Some(MODEL), Some(0), Some(false)));
        assert_eq!((click_interval(1), click_interval(20), click_interval(99)), (12, 20, 30));
    }

    #[test]
    fn history_keeps_few_images() {
        let steps: Vec<Step> = (0..5).map(|i| Step { feedback: format!("r{i}"), elements: "[1] ok".into(), images: vec!["AA".into()], output: format!("Action: a{i}\n<tool_call></tool_call>") }).collect();
        let m = messages("sys", "Task: t", &steps, 2);
        assert_eq!(m.len(), 4);
        let all = json!(m).to_string();
        assert_eq!(all.matches("data:image").count(), 2);
        assert_eq!(all.matches("Elements:").count(), 1);
        assert!(all.contains("1. a0") && all.contains("3. a2") && !all.contains("4. a3"));
    }
}
