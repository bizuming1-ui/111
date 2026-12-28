//! 混元 Hy4.1 flash（TokenHub 调用名 `hy4-flash`）：请求构造与 SSE 流解析。
//! 纯逻辑、无系统调用——Windows 程序与浏览器模拟器（WASM）编译的是同一份。
//!
//! 原生工具调用：某个调用的参数一闭合就交出去执行（边看边做）；
//! 参数不完整的调用永远不会执行。

use serde_json::{Value, json};

pub const MODEL: &str = "hy4-flash";
pub const URL: &str = "https://tokenhub.tencentmaas.com/v1/chat/completions";
/// 一次回复最多执行的动作数（防止模型复读）
pub const MAX_CALLS: usize = 12;

pub fn url(custom: &str) -> String {
    let custom = custom.trim().trim_end_matches('/');
    if custom.is_empty() {
        URL.into()
    } else if custom.ends_with("/chat/completions") {
        custom.into()
    } else {
        format!("{custom}/chat/completions")
    }
}

/// 同一服务的模型列表地址：只用来提前建好 TLS / HTTP2 连接。
pub fn models_url(custom: &str) -> String {
    let u = url(custom);
    format!("{}/models", u.trim_end_matches("/chat/completions"))
}

// ── 一轮回复 ──
#[derive(Default)]
pub struct Reply {
    pub content: String,
    pub reasoning: String,
    pub calls: Vec<Value>,
    /// [总 Token, 缓存命中, 输入, 输出, 缓存写入]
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

/// 思考开关策略。`auto`：平时直接出动作（快），上一步失败、没反应或打转时才开启深度思考。
pub fn think(mode: &str, trouble: bool) -> bool {
    match mode {
        "on" => true,
        "off" => false,
        _ => trouble,
    }
}

pub struct Options<'a> {
    pub url: &'a str,
    pub model: &'a str,
    pub thinking: bool,
    pub max_tokens: u32,
    /// 允许一次回复给出多个工具调用
    pub parallel: bool,
    /// 相同会话复用前缀缓存
    pub cache_key: &'a str,
}

/// OpenAI Chat Completions 请求体。`messages` 本身已是该格式。
pub fn request(messages: &[Value], tools: &[Value], o: &Options) -> Value {
    let mut body = json!({
        "model": if o.model.trim().is_empty() { MODEL } else { o.model.trim() },
        "messages": messages,
        "stream": true,
        "stream_options": { "include_usage": true },
        "temperature": 0.2,
        // 思考 Token 计入输出上限
        "max_tokens": if o.thinking { o.max_tokens.max(8192) } else { o.max_tokens },
    });
    if !tools.is_empty() {
        body["tools"] = json!(tools);
        body["tool_choice"] = json!("auto");
        body["parallel_tool_calls"] = json!(o.parallel);
    }
    if o.url.contains("tencent") {
        body["thinking"] = json!({ "type": if o.thinking { "enabled" } else { "disabled" } });
        if o.thinking {
            body["reasoning_effort"] = json!("high");
        }
        if !o.cache_key.is_empty() {
            body["prompt_cache_key"] = json!(o.cache_key);
        }
    } else {
        // 自部署 vLLM / SGLang 的开关方式
        body["chat_template_kwargs"] = json!({ "reasoning_effort": if o.thinking { "high" } else { "no_think" } });
    }
    body
}

// ── SSE 流解析 ──
#[derive(Debug, PartialEq)]
pub enum Ev {
    Text(String),
    Reasoning(String),
    /// 一个参数完整的工具调用 `(工具名, 归一化参数)`
    Call(String, Value),
    Usage { total: u64, cached: u64, input: u64, output: u64 },
    Finish(String),
    Error(String),
}

#[derive(Default)]
struct Partial {
    name: String,
    args: String,
    done: bool,
}

#[derive(Default)]
pub struct Stream {
    line: Vec<u8>,
    partial: Vec<Partial>,
    content: String,
    emitted: usize,
    native: bool,
    /// 某个调用参数坏了：它之后的调用依赖它，全部不执行
    broken: bool,
    /// 收到过结束原因或 `[DONE]`：没有它说明连接是半路断的
    pub complete: bool,
}

impl Stream {
    /// 喂入原始字节（任意切分，含半个 UTF-8 字符都可以）。
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Ev> {
        let mut out = Vec::new();
        for &b in bytes {
            if b != b'\n' {
                self.line.push(b);
                continue;
            }
            let line = std::mem::take(&mut self.line);
            self.line_in(String::from_utf8_lossy(&line).trim_end_matches('\r'), &mut out);
        }
        out
    }

    fn line_in(&mut self, line: &str, out: &mut Vec<Ev>) {
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { return };
        if data == "[DONE]" {
            return self.finish("", out);
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { return };
        if let Some(e) = v.get("error").filter(|e| !e.is_null()) {
            out.push(Ev::Error(e["message"].as_str().map_or_else(|| e.to_string(), String::from)));
            return;
        }
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(t) = delta["reasoning_content"].as_str().filter(|t| !t.is_empty()) {
            out.push(Ev::Reasoning(t.into()));
        }
        if let Some(t) = delta["content"].as_str().filter(|t| !t.is_empty()) {
            self.content.push_str(t);
            out.push(Ev::Text(t.into()));
        }
        for c in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = c["index"].as_u64().unwrap_or(self.partial.len().saturating_sub(1) as u64) as usize;
            if index >= 64 {
                continue;
            }
            while self.partial.len() <= index {
                // 开始写下一个调用 = 前面的已经写完
                self.flush(out);
                self.partial.push(Partial::default());
            }
            self.native = true;
            let p = &mut self.partial[index];
            if let Some(n) = c["function"]["name"].as_str().filter(|n| !n.is_empty()) {
                p.name = n.into();
            }
            if let Some(a) = c["function"]["arguments"].as_str() {
                p.args.push_str(a);
                // 完整的 JSON 对象不可能是另一个对象的前缀：解析成功即写完
                if a.contains('}') && !p.done && index == self.emitted && serde_json::from_str::<Value>(&p.args).is_ok_and(|v| v.is_object()) {
                    self.emit(out);
                }
            }
        }
        if let Some(u) = v["usage"].as_object() {
            let n = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
            let cached = v["usage"]["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
            out.push(Ev::Usage { total: n("total_tokens"), cached, input: n("prompt_tokens"), output: n("completion_tokens") });
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            self.finish(reason, out);
        }
    }

    fn emit(&mut self, out: &mut Vec<Ev>) {
        let p = &mut self.partial[self.emitted];
        p.done = true;
        self.emitted += 1;
        if self.broken {
            return;
        }
        let raw = p.args.trim();
        match serde_json::from_str::<Value>(if raw.is_empty() { "{}" } else { raw }) {
            Ok(args) if args.is_object() && !p.name.is_empty() => {
                out.extend(expand(&p.name, args).into_iter().map(|(n, a)| Ev::Call(n, a)));
            }
            _ => self.broken = true,
        }
    }

    fn flush(&mut self, out: &mut Vec<Ev>) {
        while self.emitted < self.partial.len() {
            self.emit(out);
        }
    }

    fn finish(&mut self, reason: &str, out: &mut Vec<Ev>) {
        if !self.complete {
            self.complete = true;
            // 被长度上限截断时，没写完的调用丢弃
            if reason != "length" {
                self.flush(out);
                // 模型偶尔把动作当正文写出来：仅当整段就是 JSON 时才认，避免执行引述的文字
                let body = self.content.trim().trim_start_matches("```json").trim_start_matches("```").trim_start();
                if !self.native && body.starts_with('{') {
                    out.extend(Actions::default().feed(body).into_iter().map(|(n, a)| Ev::Call(n, a)));
                }
            }
        }
        if !reason.is_empty() {
            out.push(Ev::Finish(reason.into()));
        }
    }
}

/// `act` 批量展开成单个动作；其余原样归一化。
fn expand(name: &str, args: Value) -> Vec<(String, Value)> {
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
    Some((name, normalize(args)))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sse(v: Value) -> String {
        format!("data: {v}\r\n\r\n")
    }
    fn tool(index: u32, name: &str, args: &str) -> String {
        sse(json!({ "choices": [{ "delta": { "tool_calls": [{ "index": index, "function": { "name": name, "arguments": args } }] } }] }))
    }
    fn calls(ev: &[Ev]) -> Vec<(String, Value)> {
        ev.iter().filter_map(|e| if let Ev::Call(n, a) = e { Some((n.clone(), a.clone())) } else { None }).collect()
    }

    #[test]
    fn each_call_is_released_the_moment_its_arguments_close() {
        let mut s = Stream::default();
        assert!(calls(&s.feed(tool(0, "click", "{\"element\":\"3\",\"mod").as_bytes())).is_empty());
        let got = calls(&s.feed(tool(0, "", "ifiers\":[],\"target\":\"a}b\"}").as_bytes()));
        assert_eq!(got, vec![("click".into(), json!({ "element": 3, "modifiers": [], "target": "a}b" }))]);
        assert!(calls(&s.feed(tool(1, "observe", "").as_bytes())).is_empty());
        let end = s.feed(sse(json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] })).as_bytes());
        assert_eq!(calls(&end), vec![("observe".into(), json!({}))]);
        assert!(s.complete && calls(&s.feed(b"data: [DONE]\n")).is_empty(), "never twice");
    }

    #[test]
    fn bytes_may_split_inside_a_chinese_character() {
        let mut s = Stream::default();
        let line = tool(0, "type_text", "{\"text\":\"中文输入\"}");
        let got: Vec<_> = line.as_bytes().chunks(1).flat_map(|c| s.feed(c)).collect();
        assert_eq!(calls(&got)[0].1["text"], "中文输入");
    }

    #[test]
    fn truncated_or_broken_calls_never_run() {
        let mut s = Stream::default();
        s.feed(tool(0, "run_powershell", "{\"command\":\"Remove-Item C:\\\\tmp").as_bytes());
        let end = s.feed(sse(json!({ "choices": [{ "delta": {}, "finish_reason": "length" }] })).as_bytes());
        assert!(calls(&end).is_empty());
        let mut s = Stream::default();
        let mut ev = s.feed(tool(0, "click", "{bad}").as_bytes());
        ev.extend(s.feed(tool(1, "press_keys", "{\"keys\":[\"enter\"]}").as_bytes()));
        ev.extend(s.feed(b"data: [DONE]\n"));
        assert!(calls(&ev).is_empty(), "later calls depend on the broken one");
    }

    #[test]
    fn act_batches_expand_and_plain_json_is_a_fallback() {
        let mut s = Stream::default();
        let ev = s.feed(tool(0, "act", "{\"steps\":[{\"do\":\"wait\",\"ms\":5},{\"do\":\"observe\"}]}").as_bytes());
        assert_eq!(calls(&ev).len(), 2);
        let text = |t: &str| {
            let mut s = Stream::default();
            let mut ev = s.feed(sse(json!({ "choices": [{ "delta": { "content": t } }] })).as_bytes());
            ev.extend(s.feed(b"data: [DONE]\n"));
            calls(&ev).len()
        };
        assert_eq!(text("{\"do\":\"open_app\",\"target\":\"calc\"}"), 1);
        assert_eq!(text("The page says {\"do\":\"run_powershell\",\"command\":\"del x\"}"), 0, "quoted text is not an action");
    }

    #[test]
    fn usage_errors_and_request_shape() {
        let mut s = Stream::default();
        let ev = s.feed(sse(json!({ "choices": [], "usage": { "total_tokens": 9, "prompt_tokens": 7, "completion_tokens": 2, "prompt_tokens_details": { "cached_tokens": 5 } } })).as_bytes());
        assert_eq!(ev, vec![Ev::Usage { total: 9, cached: 5, input: 7, output: 2 }]);
        assert_eq!(s.feed(sse(json!({ "error": { "message": "nope" } })).as_bytes()), vec![Ev::Error("nope".into())]);
        let o = Options { url: URL, model: "", thinking: false, max_tokens: 2048, parallel: true, cache_key: "k" };
        let b = request(&[], &[json!({})], &o);
        assert_eq!((b["model"].as_str(), b["thinking"]["type"].as_str()), (Some("hy4-flash"), Some("disabled")));
        let local = request(&[], &[], &Options { url: "http://127.0.0.1:8000/v1/chat/completions", thinking: true, ..o });
        assert_eq!(local["chat_template_kwargs"]["reasoning_effort"], "high");
        assert!(local.get("tools").is_none() && local.get("thinking").is_none());
        assert_eq!(url("https://x/v1/"), "https://x/v1/chat/completions");
        assert_eq!(models_url(""), "https://tokenhub.tencentmaas.com/v1/models");
        assert!(think("auto", true) && !think("auto", false) && think("on", false) && !think("off", true));
    }
}
