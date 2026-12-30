//! Qwen3.8-Flash（阿里云百炼 OpenAI 兼容接口）协议层：请求体（原生 Function Calling + 混合思考 + 显式缓存）、
//! SSE 流、动作增量解析、动作映射、原生多轮消息（回传 `reasoning_content`）。
//! 纯逻辑、无系统调用——Linux / Windows 程序与浏览器模拟器（WASM）编译的是同一份代码。
//! 接口文档：https://help.aliyun.com/zh/model-studio/qwen-api-via-openai-chat-completions · /deep-thinking · /context-cache
use crate::{lenient, ril};
use serde_json::{Map, Value, json};

/// API 模型名
pub const MODEL: &str = "qwen3.8-flash";
/// 界面与日志显示名
pub const MODEL_NAME: &str = "Qwen3.8-Flash";
/// 默认接入点（华北2 北京）；国际站 Key 由线路实测自动选到 `HOST_INTL`
pub const HOST: &str = "dashscope.aliyuncs.com";
/// 新加坡接入点
pub const HOST_INTL: &str = "dashscope-intl.aliyuncs.com";
/// OpenAI 兼容接口路径前缀
pub const BASE_PATH: &str = "/compatible-mode/v1";
/// 回复（含思维链）最大长度：qwen3.8-flash 最大输出 128K
pub const MAX_OUTPUT: i64 = 131_072;
/// 一次回复最多执行的动作数（防止模型复读）
pub const MAX_CALLS: usize = 24;
/// 连点间隔范围（毫秒）
pub const CLICK_INTERVAL: (u64, u64) = (12, 30);
/// 单价：美元 / 百万 Token（输入, 命中缓存输入, 输出），按新加坡地域公开价估算。思考内容按输出计费。
pub const PRICE: (f64, f64, f64) = (0.15, 0.016, 0.47);

pub fn click_interval(ms: i64) -> u64 {
    (ms.max(0) as u64).clamp(CLICK_INTERVAL.0, CLICK_INTERVAL.1)
}

// ── 接口地址 ──

/// 旧版为其他厂商保存的接口地址一律忽略，避免百炼 Key 发给别的厂商。
pub fn foreign_endpoint(custom: &str) -> bool {
    let c = custom.to_ascii_lowercase();
    ["deepseek", "moss", "mosi", "tencent", "hunyuan", "openai.com", "anthropic", "wss://"].iter().any(|w| c.contains(w))
}

/// 主机名（不含端口）是否属于阿里云百炼官方
fn official_host(host: &str) -> bool {
    let host = host.split(':').next().unwrap_or("").to_ascii_lowercase();
    host == HOST || host == HOST_INTL || host == "dashscope-us.aliyuncs.com" || host.ends_with(".maas.aliyuncs.com") || host.ends_with(".dashscope.aliyuncs.com")
}

/// 留空 = 官方北京接入点。也可填工作空间域名、网关的 `https://…/v1` 或完整的 `…/chat/completions`。
pub fn url(custom: &str) -> String {
    let custom = custom.trim().trim_end_matches('/');
    let mut base = if custom.is_empty() || foreign_endpoint(custom) {
        format!("https://{HOST}{BASE_PATH}")
    } else if custom.contains("://") {
        custom.into()
    } else {
        format!("https://{custom}")
    };
    // 只填了官方主机名：补上兼容模式路径
    if is_official(&base) && base.split_once("://").is_some_and(|x| !x.1.contains('/')) {
        base += BASE_PATH;
    }
    if base.ends_with("/chat/completions") { base } else { format!("{base}/chat/completions") }
}

/// 候选接入点：没有自定义地址时同时实测北京与新加坡（Key 与地域绑定，另一地域会返回 401）。
pub fn candidates(custom: &str) -> Vec<String> {
    let c = custom.trim();
    if c.is_empty() || foreign_endpoint(c) {
        vec![url(""), url(HOST_INTL)]
    } else {
        vec![url(c)]
    }
}

/// 同一主机的模型列表地址：用来实测线路往返并预热连接（不消耗 Token、不发送屏幕）。
pub fn probe_url(chat: &str) -> String {
    format!("{}/models", chat.strip_suffix("/chat/completions").unwrap_or(chat))
}

/// 是否为百炼官方主机（决定是否做线路择优与显式缓存）。只看主机名。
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

/// 一条线路的实测结果：`(地址下标, 是否直连, Some((状态码, 热连接往返毫秒)))`，`None` = 不通
pub type Probe = (usize, bool, Option<(u32, u64)>);

/// 启动实测时，首个有效答复到达后最多再等其他线路这么久（毫秒）：一条不通的线路不再拖住首个请求
pub const PROBE_GRACE_MS: u64 = 350;

/// 这个状态码是接口本身的答复（可据此提前定线路）
pub fn probe_answered(status: u32) -> bool {
    status == 200
}

/// 从实测结果里选线路：同等速度保留靠前的选项（首选地址、系统代理）。结果到达顺序不影响结论。
pub fn pick_route(results: &[Probe]) -> Option<(usize, bool, u64)> {
    let mut ordered = results.to_vec();
    ordered.sort_by_key(|r| (r.0, r.1));
    // 有接入点接受了 Key（200）时，不再考虑拒绝它的接入点（另一地域的 401 往往更快）
    if ordered.iter().any(|r| r.2.is_some_and(|x| x.0 == 200)) {
        ordered.retain(|r| r.2.is_some_and(|x| x.0 == 200));
    }
    let mut best: Option<(usize, bool, u64)> = None;
    for &(i, direct, r) in &ordered {
        let Some((status, ms)) = r else { continue };
        // 直连的状态码须与代理一致，避免把网关拦截页当成“更快”
        let system = ordered.iter().find(|x| x.0 == i && !x.1).and_then(|x| x.2);
        if direct && system.is_some_and(|x| x.0 != status) {
            continue;
        }
        if best.is_none_or(|b| prefer_direct(Some(b.2), Some(ms))) {
            best = Some((i, direct, ms));
        }
    }
    best
}

// ── 瞬时故障 ──

/// 一步最多自动重发次数
pub const MAX_RETRIES: u32 = 2;

/// 网络、断流、限流、服务端 5xx：第 `tried + 1` 次重发前等待的毫秒；`None` = 不重发。
/// 调用方只在**还没有任何动作交出**时才可使用（已执行的动作绝不重放）。
pub fn retry_delay(error: &str, tried: u32) -> Option<u64> {
    if tried >= MAX_RETRIES {
        return None;
    }
    if error.contains("429") {
        return Some(800 << tried);
    }
    let transient = ["Network", "Stream", "HTTP 5"].iter().any(|w| error.contains(w));
    transient.then_some(if tried == 0 { 50 } else { 600 })
}

/// 发出请求后连一个字节（含排队时的保活注释）都收不到，多少秒视为僵死连接。
/// `base` 为设置里的单步等待秒数；与思考强度无关：思考内容是流式返回的。
pub fn first_byte_limit_secs(base: u64) -> u64 {
    base.max(30)
}

/// 断流时已经执行过部分动作：如实告诉模型，避免它以为整批都做完了
pub fn cut_note(received: usize) -> String {
    format!("[Network] Your previous reply was cut off after {received} action(s); anything you intended after them was NOT received. Check the screen and issue only the remaining actions.")
}

/// 本步思考强度。qwen3.8-flash 实际只有三档：low / medium / xhigh（思维链预算 4096 / 16384 / 262144）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Think {
    /// 不思考：首字最快（旁路是非题、定位复核）
    #[default]
    Off,
    /// 轻度思考（low）
    Low,
    /// 深度思考（medium）
    High,
    /// 超级深度思考（xhigh，模型最强档）
    Max,
}

impl Think {
    /// 接口的 `reasoning_effort` 取值
    pub fn effort(self) -> Option<&'static str> {
        match self {
            Think::Off => None,
            Think::Low => Some("low"),
            Think::High => Some("medium"),
            Think::Max => Some("xhigh"),
        }
    }
}

/// 本步用哪一档。`trouble` 是连续出问题（失败、没反应、打转）的步数，`step` 从 1 开始。
/// - `smart`（默认）：第一步与任何一次出问题都用超级深度（max），其余步骤深度思考（high）
/// - `max`：每步超级深度思考
/// - `on`：每步深度思考，连续两步出问题升到超级深度
/// - `fast`：第一步超级深度，常规步轻度（low），出问题升档——连点节奏最快
/// - `auto`：极速档，平时不思考，出问题时才思考
/// - `off`：从不思考
pub fn careful(mode: &str, trouble: u32, step: usize) -> Think {
    match mode {
        "max" => Think::Max,
        "on" if trouble >= 2 => Think::Max,
        "on" => Think::High,
        "off" => Think::Off,
        "auto" => match trouble {
            0 => Think::Off,
            1 => Think::High,
            _ => Think::Max,
        },
        "fast" if trouble >= 2 || step <= 1 => Think::Max,
        "fast" if trouble == 1 => Think::High,
        "fast" => Think::Low,
        _ if trouble >= 1 || step <= 1 => Think::Max,
        _ => Think::High,
    }
}

// ── 请求 ──
#[derive(Clone, Copy, Default)]
pub struct Options {
    pub think: Think,
    pub max_tokens: i64,
    /// 关闭“连续点击”时不让模型并行给出多个调用
    pub single: bool,
    /// 高清模式：让服务端按最高 1600 万像素处理截图
    pub hi_res: bool,
    /// 显式上下文缓存（仅百炼官方接入点）
    pub cache: bool,
}

/// `tools` 为空时不带工具字段（复核、子任务等纯文字提问）。
pub fn request(messages: &[Value], tools: &[Value], o: Options) -> Value {
    let thinking = o.think != Think::Off;
    let mut messages = messages.to_vec();
    if o.cache && !tools.is_empty() {
        mark_cache(&mut messages);
    }
    let mut body = json!({
        "model": MODEL,
        "stream": true,
        "stream_options": { "include_usage": true },
        "enable_thinking": thinking,
    });
    // 历史里带着几张 Base64 截图：直接移交所有权。写在 json! 里会整份再复制一遍，白白推迟发出请求
    body["messages"] = Value::Array(messages);
    // `max_completion_tokens` 同时约束思维链与回答：思考档位越高给得越宽，避免动作被截断
    let max_tokens = match o.think {
        Think::Off => o.max_tokens,
        Think::Low => o.max_tokens.max(32_768),
        Think::High => o.max_tokens.max(65_536),
        Think::Max => o.max_tokens.max(MAX_OUTPUT),
    };
    body["max_completion_tokens"] = json!(max_tokens.min(MAX_OUTPUT));
    if let Some(effort) = o.think.effort() {
        body["reasoning_effort"] = json!(effort);
        body["preserve_thinking"] = json!(true);
    } else {
        body["temperature"] = json!(0);
    }
    if o.hi_res {
        body["vl_high_resolution_images"] = json!(true);
    }
    if !tools.is_empty() {
        body["tools"] = json!(tools);
        body["parallel_tool_calls"] = json!(!o.single);
        // 数组参数（坐标、按键）也逐段流式返回，动作可以更早开始执行
        body["tool_stream"] = json!(true);
    }
    body
}

/// 显式缓存断点（最多 4 个）：系统提示词 + 工具定义一个；最新一步里下一轮仍逐字保留的部分一个。
fn mark_cache(messages: &mut [Value]) {
    let mark = json!({ "type": "ephemeral" });
    if let Some(first) = messages.first_mut()
        && first["role"] == "system"
        && let Some(text) = first["content"].as_str().map(str::to_string)
    {
        first["content"] = json!([{ "type": "text", "text": text, "cache_control": mark }]);
    }
    if let Some(parts) = messages.iter_mut().rev().find(|m| m["role"] == "user").and_then(|m| m["content"].as_array_mut()) {
        // 第一张图之后紧跟的反馈文字下一轮仍在；放大图与控件列表只发一次，不打标记
        let lasting = |p: &Value| p["text"].as_str().is_some_and(|t| !t.starts_with("Elements:"));
        let at = match parts.iter().position(|p| p["type"] == "image_url") {
            Some(image) => Some(image + usize::from(parts.get(image + 1).is_some_and(lasting))),
            // 复用上一张截图的步骤没有图：标在反馈文字上，缓存不断档
            None => parts.iter().position(lasting),
        };
        if let Some(at) = at {
            parts[at]["cache_control"] = mark;
        }
    }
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
    /// 按公开单价估算（美元）
    pub fn usd(&self) -> f64 {
        let miss = self.input.saturating_sub(self.cached);
        (miss as f64 * PRICE.0 + self.cached as f64 * PRICE.1 + self.output as f64 * PRICE.2) / 1e6
    }
}

/// 本轮结果
#[derive(Default)]
pub struct Reply {
    pub content: String,
    /// 本轮完整思考内容：带工具的后续请求必须原样回传
    pub reasoning: String,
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
    /// 只允许一个动作（设置里关闭了“连续点击”）
    pub single: bool,
    scan: Scanner,
    /// 原生 `tool_calls`：按序号拼接 (名称, 参数)
    native: Vec<(String, String)>,
    /// 已经交出执行的原生调用个数（按序号）
    native_sent: usize,
    emitted: usize,
    /// 本轮所有解析出的调用（规范形式, 本地动作起点, 个数），写进历史用
    canon: Vec<(Value, usize, usize)>,
    /// 正在边收边执行的 `ril` 程序
    live: Option<LiveRil>,
}

/// 一个原生 `ril` 调用的流式执行状态
#[derive(Default)]
struct LiveRil {
    arg: ril::ProgramArg,
    reader: ril::Reader,
    /// 已解出的程序文本（写进历史）
    program: String,
    /// 它在 `canon` 里的位置
    slot: Option<usize>,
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
        self.drain_native(&mut out);
        if let Some(f) = choice["finish_reason"].as_str() {
            self.finish = f.into();
        }
        out
    }

    /// 参数本身是完整调用、只是少了个括号时补齐（停在字符串中间的不补）
    fn emit_raw(&mut self, raw: &str, out: &mut Vec<Ev>) {
        let parsed = if raw.trim_start().starts_with(XML_CALL) { xml_call(raw) } else { lenient::repair_json(raw).and_then(named) };
        match parsed {
            Some((name, args)) => self.emit_call(&name, args, out),
            None => {
                self.emitted += 1;
                out.push(Ev::Call("invalid".into(), json!({ "raw": raw })));
            }
        }
    }

    /// 参数已经是完整 JSON 对象的原生调用按序号立即交出（不等整个回复结束）。
    /// 完整的 JSON 对象不可能是另一个更长对象的前缀，因此能解析成功就说明参数收全了。
    fn drain_native(&mut self, out: &mut Vec<Ev>) {
        while let Some((name, args)) = self.native.get(self.native_sent) {
            if name == "ril" {
                let args = args.clone();
                match self.stream_ril(&args, out) {
                    Streamed::Done => continue,
                    Streamed::More => break,
                    Streamed::Whole => {}
                }
            }
            let Some((name, args)) = self.native.get(self.native_sent) else { break };
            if name.is_empty() || !args.trim_end().ends_with('}') {
                break;
            }
            let Ok(v @ Value::Object(_)) = serde_json::from_str::<Value>(args) else { break };
            let name = name.clone();
            self.native_sent += 1;
            self.emit_call(&name, v, out);
        }
    }

    /// `ril` 程序的参数还在路上：事件一闭合就交出执行，不等整个参数收完。
    fn stream_ril(&mut self, args: &str, out: &mut Vec<Ev>) -> Streamed {
        let mut live = self.live.take().unwrap_or_default();
        let text = live.arg.feed(args);
        if live.arg.rejected {
            return Streamed::Whole;
        }
        let mut steps = Vec::new();
        live.program.push_str(&text);
        live.reader.feed(&text, &mut steps);
        if live.arg.closed {
            live.reader.finish(&mut steps);
        }
        self.run_ril(&mut live, steps, out);
        if live.arg.closed && args.trim_end().ends_with('}') && serde_json::from_str::<Value>(args).is_ok() {
            if live.slot.is_none() {
                self.run_ril(&mut live, vec![ril::Step::Bad("empty program".into())], out);
            }
            self.native_sent += 1;
            return Streamed::Done;
        }
        self.live = Some(live);
        Streamed::More
    }

    /// 执行若干事件，并随时更新历史记录：断流时历史里也有已经执行过的部分
    fn run_ril(&mut self, live: &mut LiveRil, steps: Vec<ril::Step>, out: &mut Vec<Ev>) {
        for (name, args) in steps.into_iter().flat_map(ril_calls) {
            if self.single && self.emitted > 0 {
                return;
            }
            let slot = *live.slot.get_or_insert_with(|| {
                self.canon.push((Value::Null, self.emitted, 0));
                self.canon.len() - 1
            });
            self.emitted += 1;
            self.canon[slot].2 += 1;
            out.push(Ev::Call(name, args));
        }
        if let Some(slot) = live.slot {
            self.canon[slot].0 = json!({ "name": "ril", "arguments": { "program": live.program } });
        }
    }

    fn emit_call(&mut self, name: &str, args: Value, out: &mut Vec<Ev>) {
        let mut calls = map_call(name, args.clone());
        if self.single {
            if self.emitted > 0 {
                return;
            }
            calls.truncate(1);
        }
        if name == "ril" || calls.iter().all(|c| c.0 != "invalid") {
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
        // 只有确认“说完了”才允许补括号。断流、长度截断时 `[500,3` 补齐后同样“能解析”，
        // 但坐标是残缺的（本应是 3xx），执行就是误点
        let complete = self.server_confirmed_end();
        // 模型偶尔少写末尾的花括号：补齐后能完整解析才执行
        if let Some((raw, closed)) = self.scan.unclosed()
            && serde_json::from_str::<Value>(&raw).is_ok()
            // 模型自己写出了结束标签，同样说明调用写完了（原有容错）
            && (complete || (closed && self.finish != "length"))
        {
            self.emit_raw(&raw, &mut out);
        }
        // 停在半路的 `ril` 程序：已闭合的事件已经执行，半截的丢弃并如实告诉模型
        if let Some(mut live) = self.live.take() {
            if !live.arg.closed {
                self.run_ril(&mut live, vec![ril::Step::Bad("the program was cut off; its unfinished end was not run".into())], &mut out);
            }
            self.native_sent += 1;
        }
        // 剩下的原生调用：无参数的工具补 `{}`；截断的绝不猜测执行
        for (name, args) in std::mem::take(&mut self.native).into_iter().skip(self.native_sent) {
            let args = if args.trim().is_empty() { "{}".to_string() } else { args };
            let parsed = match serde_json::from_str::<Value>(&args) {
                Ok(v) => Some(v),
                Err(_) if complete => lenient::repair_json(&args),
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

    /// 服务端是否明确说“这条回复说完了”
    fn server_confirmed_end(&self) -> bool {
        matches!(self.finish.as_str(), "stop" | "tool_calls")
    }

    /// 一个动作都没解析出来时的兜底。旧版在这里静默丢弃，模型和日志都看不到原因。
    fn salvage(&mut self, out: &mut Vec<Ev>) {
        // 只漏出 XML 调用、没有外层标签
        if self.server_confirmed_end()
            && !self.content.contains("<tool_call>")
            && let Some((name, args)) = xml_call(&self.content)
        {
            return self.emit_call(&name, args, out);
        }
        // 漏写标签的裸 JSON
        if !self.content.contains("<tool_call>")
            && let (Some(a), Some(b)) = (self.content.find('{'), self.content.rfind('}'))
            && a < b
            && let Some((name, args)) = serde_json::from_str::<Value>(&self.content[a..=b]).ok().filter(|v| v.get("name").is_some()).and_then(named)
        {
            return self.emit_call(&name, args, out);
        }
        // 只在服务端明确正常结束时继续；截断或断流一律不猜
        if !self.server_confirmed_end() {
            return;
        }
        // 明显想调用工具但没走原生接口：把原文交还给模型和日志
        if self.content.contains("<tool_call") || self.content.contains(XML_CALL) {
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

/// 正文里可以展示给用户的长度：到第一个动作标记（含被分包切开的半截标记）为止。
pub fn visible_len(s: &str) -> usize {
    const TAGS: [&str; 2] = ["<tool_call>", XML_CALL];
    s.match_indices('<').find(|&(i, _)| TAGS.iter().any(|tag| s[i..].starts_with(tag) || tag.starts_with(&s[i..]))).map_or(s.len(), |(i, _)| i)
}

/// Qwen 原生工具模板 `<function=名称><parameter=键>值</parameter></function>`：
/// 正常情况下以原生 `tool_calls` 返回；接入点偶尔漏到正文时按原意解析
const XML_CALL: &str = "<function=";

/// 解析正文里漏出的 XML 形式调用；参数值能按 JSON 读就按 JSON，否则按字符串
fn xml_call(raw: &str) -> Option<(String, Value)> {
    let rest = &raw[raw.find(XML_CALL)? + XML_CALL.len()..];
    let (name, mut body) = rest.split_once('>')?;
    let mut args = Map::new();
    while let Some(at) = body.find("<parameter=") {
        let (key, tail) = body[at + "<parameter=".len()..].split_once('>')?;
        let (value, next) = tail.split_once("</parameter>")?;
        let value = value.strip_prefix('\n').unwrap_or(value);
        let value = value.strip_suffix('\n').unwrap_or(value);
        let parsed = serde_json::from_str::<Value>(value.trim()).ok().filter(|v| !v.is_string() && !(key.trim() == "text" && v.is_number()));
        args.insert(key.trim().to_string(), parsed.unwrap_or_else(|| json!(value)));
        body = next;
    }
    let name = name.trim();
    // 必须看到结束标签：半截调用绝不执行
    (!name.is_empty() && body.contains("</function>")).then(|| (name.to_string(), Value::Object(args)))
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
    /// 返回 (补齐后的 JSON, 模型是否写出了结束标签)
    fn unclosed(&mut self) -> Option<(String, bool)> {
        if !self.inside || self.depth == 0 || self.string {
            return None;
        }
        let rest = &self.buf[self.start..];
        let closed = rest.contains("</tool_call>");
        let body = rest.split("</tool_call>").next()?.trim_end();
        let raw = format!("{body}{}", "}".repeat(self.depth));
        self.depth = 0;
        Some((raw, closed))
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
            } else if self.depth == 0 && bytes[i..].starts_with(XML_CALL.as_bytes()) {
                // XML 形式：整段到 `</function>` 才算完整（参数里的花括号不能当 JSON 调用）
                let Some(end) = self.buf[i..].find("</function>") else { break };
                out.push(self.buf[i..i + end + "</function>".len()].to_string());
                i += end + "</function>".len();
                continue;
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

/// `ril` 的处理结果
enum Streamed {
    /// 这个调用处理完了
    Done,
    /// 等更多参数
    More,
    /// 参数不是可流式读取的形状：收全后整体解析
    Whole,
}

// ── 动作映射 ──

/// 一个 RIL 事件 → 本地动作
fn ril_calls(step: ril::Step) -> Vec<(String, Value)> {
    match step {
        ril::Step::Act(args) => map_call("computer_use", args),
        ril::Step::Bad(raw) => vec![("invalid".into(), json!({ "raw": format!("ril: {raw}") }))],
    }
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

/// `computer_use` / 本地函数调用 → 本地工具（名称, 参数）。
pub fn map_call(name: &str, args: Value) -> Vec<(String, Value)> {
    let (name, mut args) = lenient::unwrap_call(name, args);
    let name = name.as_str();
    if name == "ril" {
        let mut calls: Vec<_> = ril::read(args["program"].as_str().unwrap_or("")).into_iter().flat_map(ril_calls).take(MAX_CALLS).collect();
        if calls.is_empty() {
            calls = ril_calls(ril::Step::Bad("empty program".into()));
        }
        return calls;
    }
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
            // `view` 丢失会把放大图坐标当成全屏坐标，拖到错误位置
            for k in ["modifiers", "sensitive", "view"] {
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
            let keys: Vec<String> = match unstring_list(given) {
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

/// 数组被写成了字符串（实际日志：`"keys":"[\"ctrl\", \"t\"]"`）：还原成数组。单独的 `[` 键不受影响。
fn unstring_list(v: Value) -> Value {
    let parsed = v.as_str().filter(|s| s.trim_start().starts_with('[')).and_then(|s| serde_json::from_str::<Vec<String>>(s.trim()).ok());
    parsed.map_or(v, |l| json!(l))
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
                *v = unstring_list(v.take());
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
    /// 本步思考内容：带 `tools` 的请求必须把历史里每个助手轮次的 `reasoning_content` 原样回传，否则接口返回 400
    pub reasoning: String,
    /// 模型本步发出的调用（规范形式 `{name, arguments}`）和各自的执行结果
    pub calls: Vec<(Value, String)>,
    /// 本步没有重新截屏，`images` 是上一步那张的副本：上一步仍在请求里时不重复发送
    pub reuse_image: bool,
}

/// 回复里的 `Action:` 那一句
pub fn action_line(output: &str) -> String {
    let mut head = output[..visible_len(output)].trim();
    // 偶尔在正文开头带一段 <think>…</think>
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
            let detail = ["program", "target", "text", "keys", "coordinate", "command"].iter().find_map(|k| a.get(*k)).map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string)).unwrap_or_default();
            format!("{verb} {}", detail.chars().take(40).collect::<String>()).trim().to_string()
        })
        .collect();
    brief.join(", ").chars().take(100).collect()
}

fn image(b64: &str) -> Value {
    json!({ "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{b64}") } })
}

/// 历史窗口每次前移的步数：保留 `keep` 到 `keep+3` 张历史截图，前缀连续几步不变（命中上下文缓存）。
/// 窗口每前移一次，留下的 `keep` 张截图要按未命中重新计费；步子越大、`keep` 越小，重算越少。
const STRIDE: usize = 4;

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
        let mut parts: Vec<Value> = Vec::new();
        let mut text = String::new();
        if i == first {
            // 任务说明单独放在最前：历史窗口前移时，它仍与系统提示、工具定义一起命中缓存
            parts.push(json!({ "type": "text", "text": task }));
            if first > 0 {
                text += "\nPrevious actions:";
                for (k, p) in steps[..first].iter().enumerate().skip(first.saturating_sub(20)) {
                    text += &format!("\n{}. {}", k + 1, summary(&p.output, p.calls.iter().map(|c| &c.0)));
                }
            }
            text.push('\n');
        }
        text += &s.feedback;
        // 窗口前一步的调用已不在原生历史里：它的结果（查询输出、失败原因）跟着窗口首步走，不丢失
        if i == first && first > 0 {
            for (call, result) in steps[first - 1].calls.iter().filter(|c| c.1 != "ok") {
                text += &format!("\n{}: {result}", call["name"].as_str().unwrap_or("?"));
            }
        }
        // 复用的截图（只查了窗口列表、读了技能等）不重复上传、不重复计费
        let repeated = s.reuse_image && i > first && s.images.len() == 1 && steps[i - 1].images.first() == s.images.first();
        if repeated {
            text += "\n(Screen is pixel-identical to the previous screenshot above; it is still current.)";
        } else {
            parts.extend(s.images.first().map(|b| image(b)));
        }
        if !text.trim().is_empty() {
            parts.push(json!({ "type": "text", "text": text.trim() }));
        }
        // 只随最新一步发送的内容（放大图、录像帧、控件列表）全部排在后面：
        // 下一轮去掉它们时，本步的截图和文字仍逐字命中缓存
        if latest {
            parts.extend(s.images.iter().skip(1).map(|b| image(b)));
        }
        if latest && !s.elements.is_empty() {
            parts.push(json!({ "type": "text", "text": format!("Elements:\n{}", s.elements) }));
        }
        out.push(json!({ "role": "user", "content": parts }));
        if latest {
            continue;
        }
        if s.calls.is_empty() {
            out.push(json!({ "role": "assistant", "content": if s.output.is_empty() { "Action: (none)" } else { &s.output }, "reasoning_content": s.reasoning }));
            continue;
        }
        // 原生历史：assistant.tool_calls 后面必须逐个跟上 role=tool 的结果
        let id = |k: usize| format!("call_{i}_{k}");
        let calls: Vec<Value> = s.calls.iter().enumerate().map(|(k, (c, _))| json!({ "id": id(k), "type": "function", "function": { "name": c["name"], "arguments": c["arguments"].to_string() } })).collect();
        out.push(json!({ "role": "assistant", "content": s.output, "reasoning_content": s.reasoning, "tool_calls": calls }));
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
    // 已写入的字符数（逐行累加，不再每行把整段重新数一遍）
    let mut used = 0;
    for line in tree.lines() {
        let length = line.chars().count() + 1;
        if used + length > max {
            out += "…";
            break;
        }
        used += length;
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
        assert_eq!(normalize(json!({ "keys": "[\"ctrl\", \"t\"]" }))["keys"], json!(["ctrl", "t"]));
        assert_eq!(normalize(json!({ "keys": "[" }))["keys"], json!(["["]));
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
    fn thinking_requests_use_the_qwen_parameters() {
        let o = |think| Options { think, max_tokens: 4096, ..Default::default() };
        let max = request(&[], &[], o(Think::Max));
        assert_eq!((max["model"].as_str(), max["enable_thinking"].as_bool(), max["reasoning_effort"].as_str(), max["max_completion_tokens"].as_i64()), (Some("qwen3.8-flash"), Some(true), Some("xhigh"), Some(131_072)));
        assert!(max.get("temperature").is_none() && max.get("tools").is_none() && max.get("thinking_budget").is_none());
        assert_eq!(request(&[], &[], o(Think::High))["reasoning_effort"], "medium");
        assert_eq!(request(&[], &[], o(Think::Low))["reasoning_effort"], "low");
        let off = request(&[], &[json!({ "type": "function" })], o(Think::Off));
        assert_eq!((off["enable_thinking"].as_bool(), off["max_completion_tokens"].as_i64(), off["temperature"].as_i64(), off["parallel_tool_calls"].as_bool(), off["tool_stream"].as_bool()), (Some(false), Some(4096), Some(0), Some(true), Some(true)));
        for foreign in ["thinking", "reasoning_effort", "preserve_thinking", "vl_high_resolution_images"] {
            assert!(off.get(foreign).is_none(), "{foreign}");
        }
    }

    #[test]
    fn explicit_cache_marks_only_stable_prefixes() {
        let steps = vec![Step { feedback: "shot".into(), elements: "[1] ok".into(), images: vec!["a".into(), "zoom".into()], ..Default::default() }];
        let m = messages("sys", "task", &steps, 3);
        let r = request(&m, &[json!({ "type": "function" })], Options { cache: true, ..Default::default() });
        assert_eq!(r["messages"][0]["content"][0]["cache_control"]["type"], "ephemeral");
        let parts = r["messages"][1]["content"].as_array().unwrap();
        let marked: Vec<usize> = parts.iter().enumerate().filter(|p| p.1.get("cache_control").is_some()).map(|p| p.0).collect();
        assert_eq!(marked.len(), 1);
        assert_eq!(parts[marked[0]]["text"], "shot");
        assert!(request(&m, &[], Options { cache: true, ..Default::default() })["messages"][0]["content"].is_string());
    }

    #[test]
    fn leaked_qwen_xml_calls_are_executed_only_when_complete() {
        let calls = stream(&["<tool_call>\n<function=computer_use>\n<parameter=action>\nleft_click\n</parameter>\n<parameter=coordinate>\n[10, 20]\n</parameter>\n</function>\n</tool_call>"]);
        assert_eq!(calls, vec![("click".to_string(), json!({ "x": 10, "y": 20 }))]);
        let cut = stream(&["<tool_call>\n<function=computer_use>\n<parameter=action>\nleft_click\n</parameter>\n<parameter=coordinate>\n[10, 2"]);
        assert!(cut.iter().all(|c| c.0 != "click"), "{cut:?}");
    }

    #[test]
    fn history_passes_reasoning_back_for_every_assistant_turn() {
        let call = lenient::canonical("click", &json!({ "x": 1, "y": 2 }));
        let steps = [
            Step { images: vec!["a".into()], reasoning: "plan".into(), calls: vec![(call, "ok".into())], ..Default::default() },
            Step { images: vec!["b".into()], output: "Action: think".into(), ..Default::default() },
            Step { images: vec!["c".into()], ..Default::default() },
        ];
        let m = messages("sys", "task", &steps, 3);
        let assistants: Vec<&Value> = m.iter().filter(|m| m["role"] == "assistant").collect();
        assert_eq!(assistants.len(), 2);
        assert!(assistants.iter().all(|m| m["reasoning_content"].is_string()));
        assert_eq!(assistants[0]["reasoning_content"], "plan");
    }

    #[test]
    fn single_action_mode_runs_only_the_first_call() {
        let mut d = Decoder { single: true, ..Default::default() };
        let mut got = d.chunk(&native(0, "computer_use", "{\"action\":\"left_click\",\"coordinates\":[[1,2],[3,4]]}"));
        got.extend(d.chunk(&native(1, "observe", "{}")));
        got.extend(d.finish());
        assert_eq!(calls_in(&got), 1);
        assert_eq!(d.model_calls().len(), 1);
    }

    #[test]
    fn leaked_markup_is_reported_but_reasoning_drafts_never_run() {
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [{ "delta": { "reasoning_content": "<tool_call>{\"name\":\"open_app\",\"arguments\":{\"target\":\"calc\"}}</tool_call>" }, "finish_reason": "stop" }] }));
        assert!(d.finish().is_empty());
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [{ "delta": { "content": "<function=computer_use" }, "finish_reason": "stop" }] }));
        assert!(matches!(&d.finish()[..], [Ev::Call(n, _)] if n == "invalid"));
        assert_eq!(visible_len("Action: 好 <function=x"), "Action: 好 ".len());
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
    fn a_ril_program_runs_each_event_while_it_is_still_arriving() {
        let mut d = Decoder::default();
        // 第一个点击在第二个还没写完时就执行
        let first = d.chunk(&native(0, "ril", r#"{"program":"click!100,200>click!30"#));
        assert_eq!(first, vec![Ev::Call("click".into(), json!({ "x": 100, "y": 200 }))]);
        let rest = d.chunk(&native(0, "", r#"0,400>type!\"hi\">key!enter"}"#));
        assert_eq!(rest.iter().filter_map(|e| match e { Ev::Call(n, _) => Some(n.as_str()), _ => None }).collect::<Vec<_>>(), ["click", "type_text", "press_keys"]);
        d.chunk(&native(1, "observe", "{}"));
        assert!(d.finish().is_empty());
        let calls = d.model_calls();
        assert_eq!(calls.iter().map(|c| (c.1, c.2)).collect::<Vec<_>>(), [(0, 4), (4, 1)]);
        assert_eq!(calls[0].0["arguments"]["program"], "click!100,200>click!300,400>type!\"hi\">key!enter");
    }

    #[test]
    fn a_cut_off_ril_program_never_runs_its_unfinished_event() {
        for finish in [None, Some("length"), Some("tool_calls")] {
            let mut d = Decoder::default();
            let mut events = d.chunk(&native(0, "ril", r#"{"program":"click!1,2>click!500,3"#));
            if let Some(f) = finish {
                events.extend(d.chunk(&json!({ "choices": [{ "delta": {}, "finish_reason": f }] })));
            }
            // 断流（不调用 finish）时历史里也已经记下执行过的点击
            assert_eq!(d.model_calls()[0].2, 1);
            events.extend(d.finish());
            let names: Vec<_> = events.iter().filter_map(|e| match e { Ev::Call(n, _) => Some(n.as_str()), _ => None }).collect();
            assert_eq!(names, ["click", "invalid"], "{finish:?}");
        }
    }

    #[test]
    fn ril_also_works_when_the_arguments_arrive_wrapped_or_whole() {
        let mut d = Decoder::default();
        let out = d.chunk(&native(0, "ril", r#"{"arguments":{"program":"click!1,2>click!3,4"}}"#));
        assert_eq!(calls_in(&out), 2);
        assert_eq!(map_call("ril", json!({ "program": "" }))[0].0, "invalid");
        let mut single = Decoder { single: true, ..Default::default() };
        assert_eq!(calls_in(&single.chunk(&native(0, "ril", r#"{"program":"click!1,2>click!3,4"}"#))), 1);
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
    fn route_choice_ignores_arrival_order_and_dead_lines() {
        let system = (0, false, Some((200, 120)));
        let direct = (0, true, Some((200, 60)));
        assert_eq!(pick_route(&[system, direct]), Some((0, true, 60)));
        assert_eq!(pick_route(&[direct, system]), Some((0, true, 60)));
        // 差距 15 ms 以内保留系统代理
        assert_eq!(pick_route(&[(0, true, Some((200, 110))), system]), Some((0, false, 120)));
        // 另一条还没返回或不通：用已经答复的那条
        assert_eq!(pick_route(&[direct]), Some((0, true, 60)));
        assert_eq!(pick_route(&[(0, false, None), direct]), Some((0, true, 60)));
        // 直连返回的状态与代理不一致（拦截页）：不选
        assert_eq!(pick_route(&[system, (0, true, Some((403, 5)))]), Some((0, false, 120)));
        assert_eq!(pick_route(&[(0, false, None), (0, true, None)]), None);
        assert!(probe_answered(200) && !probe_answered(401) && !probe_answered(302));
        // 另一地域的 401 更快也不选：Key 只在接受它的地域可用
        assert_eq!(pick_route(&[(0, false, Some((401, 5))), (1, false, Some((200, 90)))]), Some((1, false, 90)));
    }

    #[test]
    fn transient_errors_retry_twice_and_others_never() {
        assert_eq!((retry_delay("Network error: x", 0), retry_delay("Stream interrupted", 1), retry_delay("Network error: x", 2)), (Some(50), Some(600), None));
        assert_eq!((retry_delay("Rate limited on DeepSeek (HTTP 429)", 0), retry_delay("Rate limited on DeepSeek (HTTP 429)", 1)), (Some(800), Some(1600)));
        assert!(retry_delay("DeepSeek is busy (HTTP 503)", 0).is_some());
        for fatal in ["API Key rejected (HTTP 401)", "Model Studio rejected the request (HTTP 400) stream_options", "Model Studio account is in arrears (HTTP 402)"] {
            assert_eq!(retry_delay(fatal, 0), None, "{fatal}");
        }
        assert_eq!((first_byte_limit_secs(10), first_byte_limit_secs(45)), (30, 45));
        assert!(cut_note(3).contains("after 3 action(s)"));
    }

    #[test]
    fn smart_mode_plans_deeply_then_clicks_fast() {
        assert_eq!((careful("smart", 0, 1), careful("smart", 0, 2), careful("smart", 1, 5), careful("smart", 2, 6)), (Think::Max, Think::High, Think::Max, Think::Max));
        assert_eq!((careful("fast", 0, 1), careful("fast", 0, 2), careful("fast", 1, 3)), (Think::Max, Think::Low, Think::High));
        assert_eq!((careful("on", 0, 1), careful("on", 2, 3)), (Think::High, Think::Max));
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
        assert_eq!(url("https://dashscope.aliyuncs.com/"), official);
        // 旧版保存的 DeepSeek 地址不能带着百炼 Key 发出去
        assert_eq!(url("https://api.deepseek.com/v1"), official);
        assert_eq!(url("http://127.0.0.1:9/v1/"), "http://127.0.0.1:9/v1/chat/completions");
        assert_eq!(candidates("").len(), 2);
        assert_eq!(candidates("http://127.0.0.1:9/v1").len(), 1);
        assert_eq!(probe_url(&url("")), "https://dashscope.aliyuncs.com/compatible-mode/v1/models");
        assert!(is_official(&url("")) && is_official(&candidates("")[1]) && is_official("https://ws-1.cn-beijing.maas.aliyuncs.com/x") && !is_official("https://dashscope.aliyuncs.com.evil.example/") && !is_official("https://api.deepseek.com/"));
        assert_eq!((careful("auto", 0, 1), careful("auto", 1, 2), careful("auto", 3, 4), careful("off", 3, 1), careful("max", 0, 9)), (Think::Off, Think::High, Think::Max, Think::Off, Think::Max));
        assert_eq!((click_interval(1), click_interval(20), click_interval(99)), (12, 20, 30));
    }

    #[test]
    fn qwen_usage_and_cost() {
        let mut d = Decoder::default();
        d.chunk(&json!({ "choices": [], "usage": { "prompt_tokens": 1000, "completion_tokens": 100, "prompt_tokens_details": { "cached_tokens": 400 } } }));
        assert_eq!(d.usage, Usage { input: 1000, output: 100, cached: 400 });
        assert!((d.usage.usd() - (600.0 * 0.15 + 400.0 * 0.016 + 100.0 * 0.47) / 1e6).abs() < 1e-12);
    }

    #[test]
    fn window_moves_in_strides_to_keep_the_cached_prefix() {
        assert_eq!((window_start(1, 2), window_start(5, 2), window_start(6, 2), window_start(9, 2), window_start(10, 2)), (0, 0, 4, 4, 8));
        // 默认 keep=3：请求里最多 6 张历史截图，与旧版（keep=4、步长 3）的上限相同
        assert!((1..200).all(|n| (n - window_start(n, 3)) <= 6 && (n < 3 || n - window_start(n, 3) >= 3)));
        let step = |i: usize| Step { feedback: format!("r{i}"), elements: "[1] ok".into(), images: vec!["AA".into()], output: format!("Action: a{i}"), ..Default::default() };
        let a = messages("s", "t", &(0..3).map(step).collect::<Vec<_>>(), 2);
        let b = messages("s", "t", &(0..4).map(step).collect::<Vec<_>>(), 2);
        // 下一步请求的前缀与上一步逐字相同（除去控件列表）
        assert_eq!(a[..a.len() - 1], b[..a.len() - 1]);
        assert_eq!(a.last().unwrap()["content"][1], b[a.len() - 1]["content"][1]);
    }

    #[test]
    fn a_query_result_survives_the_window_moving_past_its_call() {
        let call = lenient::canonical("run_powershell", &json!({ "command": "Get-Date" }));
        let mut steps: Vec<Step> = (0..6).map(|i| Step { feedback: format!("r{i}"), images: vec!["a".into()], ..Default::default() }).collect();
        steps[3].calls = vec![(call, "exit 0 MARKER".into())];
        // keep=2、6 步：窗口从第 4 步开始，产生输出的第 3 步（下标）已被裁掉
        assert_eq!(window_start(6, 2), 4);
        let all = json!(messages("sys", "task", &steps, 2)).to_string();
        assert_eq!(all.matches("MARKER").count(), 1);
    }

    #[test]
    fn history_keeps_few_images() {
        let steps: Vec<Step> = (0..5).map(|i| Step { feedback: format!("r{i}"), elements: "[1] ok".into(), images: vec!["AA".into()], output: format!("Action: a{i}\n<tool_call></tool_call>"), ..Default::default() }).collect();
        let steps: Vec<Step> = steps.into_iter().chain([Step { feedback: "r5".into(), elements: "[1] ok".into(), images: vec!["AA".into()], ..Default::default() }]).collect();
        let m = messages("sys", "Task: t", &steps, 2);
        assert_eq!(m.len(), 4);
        let all = json!(m).to_string();
        assert_eq!(all.matches("data:image").count(), 2);
        assert_eq!(all.matches("Elements:").count(), 1);
        assert!(all.contains("1. a0") && all.contains("4. a3") && !all.contains("5. a4"));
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

#[cfg(test)]
mod reliability_tests {
    use super::*;

    fn delta(content: &str) -> Value {
        json!({ "choices": [{ "delta": { "content": content } }] })
    }
    fn native(args: &str, finish: Option<&str>) -> Value {
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "name": "computer_use", "arguments": args } }] }, "finish_reason": finish }] })
    }
    fn runs_a_click(events: &[Ev]) -> bool {
        events.iter().any(|e| matches!(e, Ev::Call(n, _) if n == "click"))
    }

    #[test]
    fn a_dropped_stream_never_clicks_a_half_received_coordinate() {
        for finish in [None, Some("length"), Some("insufficient_system_resource")] {
            let mut d = Decoder::default();
            d.chunk(&delta("Action: go"));
            d.chunk(&native(r#"{"action":"left_click","coordinate":[500,3"#, finish));
            assert!(!runs_a_click(&d.finish()), "{finish:?}");
        }
        let mut d = Decoder::default();
        d.chunk(&delta(r#"<tool_call>{"name":"click","arguments":{"x":500,"y":3"#));
        assert!(!runs_a_click(&d.finish()));
        // 服务端确认说完、只是少了括号：照旧补齐执行（原有容错保留）
        let mut d = Decoder::default();
        d.chunk(&native(r#"{"action":"left_click","coordinate":[500,300]"#, Some("tool_calls")));
        assert!(runs_a_click(&d.finish()));
    }

    #[test]
    fn a_drag_inside_the_zoomed_view_keeps_the_view() {
        let calls = map_call("computer_use", json!({ "action": "left_click_drag", "coordinate": [1, 2], "coordinate2": [3, 4], "view": "zoom" }));
        assert_eq!(calls[0].1["view"], "zoom");
    }

    fn step(feedback: &str, images: &[&str]) -> Step {
        Step { feedback: feedback.into(), elements: "[1] Button".into(), images: images.iter().map(|s| s.to_string()).collect(), ..Default::default() }
    }

    /// 上一轮发过的用户消息，在下一轮里必须仍是逐字前缀
    #[test]
    fn history_keeps_the_previous_request_as_a_prefix() {
        let mut steps = vec![step("one", &["a", "zoom"])];
        let before = messages("sys", "task", &steps, 4);
        steps.push(step("two", &["b"]));
        let after = messages("sys", "task", &steps, 4);
        let old = before[1]["content"].as_array().unwrap();
        let new = after[1]["content"].as_array().unwrap();
        assert_eq!(&old[..new.len()], &new[..]);
        assert_eq!(new.len(), 3, "task, screenshot, feedback");
    }

    #[test]
    fn a_reused_screenshot_is_sent_once() {
        let steps = vec![step("one", &["same"]), Step { reuse_image: true, ..step("two", &["same"]) }];
        let all = json!(messages("sys", "task", &steps, 4)).to_string();
        assert_eq!(all.matches("data:image/jpeg").count(), 1);
        assert!(all.contains("pixel-identical"));
        // 窗口里的第一步必须带图
        let one = json!(messages("sys", "task", &steps[1..], 4)).to_string();
        assert_eq!(one.matches("data:image/jpeg").count(), 1);
    }

    #[test]
    fn an_unchanged_screen_is_not_uploaded_again_and_stays_cached() {
        let shot = |feedback: &str, reuse_image| Step { feedback: feedback.into(), images: vec!["AAAA".into()], reuse_image, elements: "1 button".into(), ..Default::default() };
        let m = messages("sys", "task", &[shot("first", false), shot("second", true)], 3);
        assert_eq!(m.iter().map(Value::to_string).collect::<String>().matches("image_url\":{").count(), 1);
        let r = request(&m, &[json!({})], Options { cache: true, ..Default::default() });
        let last = r["messages"].as_array().unwrap().last().unwrap()["content"].as_array().unwrap();
        assert!(last[0]["text"].as_str().unwrap().contains("pixel-identical"));
        assert_eq!(last[0]["cache_control"]["type"], "ephemeral");
        assert!(last[1]["cache_control"].is_null(), "the element list is sent once and never marked");
    }
}
