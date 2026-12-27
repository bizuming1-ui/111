//! MOSS-VL-Realtime-1.0：协议状态机、动作解析、提示词编排。
//! 纯逻辑、无系统调用——Windows 程序与浏览器模拟器（WASM）编译的是同一份。
//!
//! 接口约束（platform.moss.cn 文档）：只收 JPEG/PNG/WebP 帧与文字，只回文字；
//! 帧与提问共用连续 seq_no；每帧要等 ready 才发二进制、等 accepted 才发下一帧；
//! 提问之后要继续送帧，回答在后续帧处理完才出现；每账号同时 1 路会话；按会话时长计费。

use serde_json::{Value, json};

pub const MODEL: &str = "moss-vl-realtime-1.0";
pub const URL: &str = "wss://api.moss.cn/v1/realtime?model=moss-vl-realtime-1.0";
/// `act` 批量里允许的动作
pub const STEP_TOOLS: &[&str] = &["click", "hover", "type_text", "press_keys", "scroll", "drag", "open_app", "focus_window", "wait", "wait_for", "zoom", "observe"];
/// 服务端建议上下文 131072；留出余量后换新会话
pub const ROTATE_TOKENS: u64 = 90_000;
/// 服务端排队事件达到这个数就先不送新帧，保证模型看到的总是最新画面
const MAX_PENDING: u64 = 3;

pub fn url(custom: &str) -> String {
    let custom = custom.trim();
    if custom.is_empty() { URL.into() } else { custom.into() }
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

// ── 协议状态机 ──
#[derive(Debug, PartialEq)]
pub enum Out {
    Text(String),
    Binary(Vec<u8>),
}

#[derive(Debug, PartialEq)]
pub enum Ev {
    Ready,
    /// 当前提问的回答增量
    Delta(String),
    /// 一个回答段结束
    End,
    Silence,
    Usage { total: u64, input: u64, output: u64 },
    Closed(String),
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum Frame {
    Idle,
    AwaitReady,
    AwaitAccept,
}

#[derive(PartialEq, Clone, Debug)]
enum Ask {
    None,
    /// 等一张提问之后抓的新画面
    NeedFrame(String),
    /// 已发出提问，等 accepted
    Sent,
    /// 等回答（`turn` 之前的旧回答一律丢弃）
    Waiting,
}

pub struct Driver {
    pub ready: bool,
    pub closed: bool,
    pub context_tokens: u64,
    pub frames: u64,
    seq: u64,
    frame: Frame,
    data: Vec<u8>,
    ask: Ask,
    turn: Option<u64>,
    /// 已发出、还没 accepted 的提问（这期间不能发帧，否则序号错位）
    unacked: bool,
    prompt_seq: u64,
    /// 提问时正在途中的旧帧：它被接受后不能立刻发问
    stale: bool,
    /// 提问后还欠一帧（服务端要处理到后续帧才回答）
    owe_frame: bool,
    pending: u64,
    last_frame_ms: Option<u64>,
    /// 节拍：上一帧占用的时间槽与帧间隔。按槽推进，轮询抖动不累积成掉帧
    slot_ms: Option<u64>,
    interval_ms: u64,
    last_ts: f64,
    max_new_tokens: u32,
}

impl Driver {
    pub fn new(max_new_tokens: u32) -> Self {
        Driver {
            ready: false,
            closed: false,
            context_tokens: 0,
            frames: 0,
            seq: 0,
            frame: Frame::Idle,
            data: Vec::new(),
            ask: Ask::None,
            turn: None,
            unacked: false,
            prompt_seq: 0,
            stale: false,
            owe_frame: false,
            pending: 0,
            last_frame_ms: None,
            slot_ms: None,
            interval_ms: 100,
            last_ts: -1.0,
            max_new_tokens,
        }
    }

    /// 排队一个提问；会先送一张新画面，再发问题。
    pub fn ask(&mut self, prompt: String) {
        self.ask = Ask::NeedFrame(prompt);
        self.stale = self.frame != Frame::Idle;
        self.turn = None;
        self.owe_frame = false;
    }

    /// 本轮结束（超时、取消或已拿到动作）：之后的增量丢弃。
    pub fn finish(&mut self) {
        self.ask = Ask::None;
        self.turn = None;
        self.owe_frame = false;
    }

    pub fn busy(&self) -> bool {
        self.ask != Ask::None
    }

    /// 提问或回答正等着下一帧：不受节拍限制。
    pub fn urgent(&self) -> bool {
        matches!(self.ask, Ask::NeedFrame(_)) || self.owe_frame
    }

    /// 帧头已发、还没收到 ready：这时预抓下一帧为时过早。
    pub fn awaiting_ready(&self) -> bool {
        self.frame == Frame::AwaitReady
    }

    /// 距下一个节拍还有多少毫秒（0 = 现在就该送）。
    pub fn due_in(&self, now_ms: u64) -> u64 {
        if self.urgent() { 0 } else { self.slot_ms.map_or(0, |t| (t + self.interval_ms).saturating_sub(now_ms)) }
    }

    /// 现在该不该抓一帧送出。`changed`：桌面自上一帧后有变化（恒速推流时传 true）；`fps`：帧率上限。
    pub fn wants_frame(&mut self, now_ms: u64, changed: bool, fps: u32) -> bool {
        self.interval_ms = 1000 / fps.clamp(1, 10) as u64;
        if !self.ready || self.closed || self.frame != Frame::Idle || self.unacked {
            return false;
        }
        if self.urgent() {
            return true;
        }
        if self.pending >= MAX_PENDING {
            return false;
        }
        let since = self.last_frame_ms.map_or(u64::MAX, |t| now_ms.saturating_sub(t));
        // 静止时 1 秒一帧心跳；等回答时 0.5 秒，让模型尽快开口
        let heartbeat = if self.ask == Ask::Waiting { 500 } else { 1000 };
        (changed && self.due_in(now_ms) == 0) || since >= heartbeat
    }

    pub fn frame(&mut self, now_ms: u64, jpeg: Vec<u8>) -> Vec<Out> {
        if !self.ready || self.closed || self.frame != Frame::Idle || self.unacked {
            return vec![];
        }
        let ts = (now_ms as f64 / 1000.0).max(self.last_ts + 0.001);
        self.last_ts = ts;
        self.last_frame_ms = Some(now_ms);
        // 晚到不超过一个间隔就沿用原节拍；提前（提问插帧）或久停后从现在重新起拍
        let next = self.slot_ms.map(|t| t + self.interval_ms);
        self.slot_ms = Some(match next {
            Some(n) if n <= now_ms && now_ms - n < self.interval_ms => n,
            _ => now_ms,
        });
        self.data = jpeg;
        self.frame = Frame::AwaitReady;
        vec![Out::Text(json!({ "type": "input.frame", "seq_no": self.seq, "timestamp": ts, "mime_type": "image/jpeg" }).to_string())]
    }

    pub fn on_message(&mut self, text: &str) -> (Vec<Out>, Vec<Ev>) {
        let (mut out, mut ev) = (Vec::new(), Vec::new());
        let Ok(v) = serde_json::from_str::<Value>(text) else { return (out, ev) };
        let turn = v["turn_id"].as_u64();
        let current = self.ask == Ask::Waiting && self.turn.is_some_and(|t| turn.is_none_or(|x| x >= t));
        if let Some(p) = v["pending_events"].as_u64() {
            self.pending = p;
        }
        match v["type"].as_str().unwrap_or("") {
            "session.created" => out.push(Out::Text(json!({ "type": "session.configure", "prompt": "", "max_new_tokens": self.max_new_tokens, "include_usage": false }).to_string())),
            "session.ready" => {
                self.ready = true;
                ev.push(Ev::Ready);
            }
            "input.frame.ready" => {
                if self.frame == Frame::AwaitReady {
                    self.frame = Frame::AwaitAccept;
                    out.push(Out::Binary(std::mem::take(&mut self.data)));
                }
            }
            "input.frame.accepted" => {
                if self.frame == Frame::AwaitAccept {
                    self.frame = Frame::Idle;
                    self.seq += 1;
                    self.frames += 1;
                    if std::mem::take(&mut self.stale) {
                    } else if let Ask::NeedFrame(prompt) = &self.ask {
                        out.push(Out::Text(json!({ "type": "input.prompt", "seq_no": self.seq, "prompt": prompt, "final": false }).to_string()));
                        self.ask = Ask::Sent;
                        (self.unacked, self.prompt_seq) = (true, self.seq);
                    } else {
                        self.owe_frame = false;
                    }
                }
            }
            "input.prompt.accepted" => {
                if std::mem::take(&mut self.unacked) {
                    self.seq += 1;
                    if self.ask == Ask::Sent {
                        self.ask = Ask::Waiting;
                        self.owe_frame = true;
                    }
                }
            }
            "input.prompt.processed" => {
                if self.ask == Ask::Waiting && v["seq_no"].as_u64().is_none_or(|s| s == self.prompt_seq) {
                    self.turn = Some(turn.unwrap_or(0));
                }
            }
            "response.text.delta" if current => {
                if let Some(d) = v["delta"].as_str() {
                    ev.push(Ev::Delta(d.into()));
                }
            }
            "response.done" => {
                let u = &v["usage"]["cumulative"];
                if let Some(total) = u["total_tokens"].as_u64() {
                    // 交叉注意力结构下视觉 Token 不进解码序列，上下文占用按文本 Token 计
                    self.context_tokens = u["text_tokens"].as_u64().unwrap_or(total);
                    ev.push(Ev::Usage { total, input: u["vision_tokens"].as_u64().unwrap_or(0) + u["text_input_tokens"].as_u64().unwrap_or(0), output: u["text_output_tokens"].as_u64().unwrap_or(0) });
                }
                if current {
                    ev.push(Ev::End);
                }
            }
            "response.turn.silence" => ev.push(Ev::Silence),
            "input.frame.rejected" => self.close(&mut ev, format!("frame rejected: {}", reason(&v))),
            "error" => self.close(&mut ev, reason(&v)),
            "session.done" => self.close(&mut ev, format!("session ended ({})", v["reason"].as_str().unwrap_or("done"))),
            _ => {}
        }
        (out, ev)
    }

    fn close(&mut self, ev: &mut Vec<Ev>, why: String) {
        self.closed = true;
        self.ready = false;
        ev.push(Ev::Closed(why));
    }
}

fn reason(v: &Value) -> String {
    [&v["message"], &v["error"]["message"], &v["reason"], &v["code"], &v["error"]["code"]]
        .into_iter()
        .find_map(|x| x.as_str())
        .unwrap_or("server error")
        .into()
}

pub fn abort() -> String {
    json!({ "type": "session.abort" }).to_string()
}

// ── 动作解析：模型逐行输出 JSON，每闭合一个对象立即交出 ──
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
    /// 返回本次新闭合的动作 `(工具名, 参数)`。
    pub fn feed(&mut self, delta: &str) -> Vec<(String, Value)> {
        self.buf.push_str(delta);
        let mut out = Vec::new();
        let bytes = self.buf.as_bytes();
        while self.scan < bytes.len() {
            let c = bytes[self.scan];
            if self.string {
                match c {
                    _ if self.escape => self.escape = false,
                    b'\\' => self.escape = true,
                    b'"' => self.string = false,
                    _ => {}
                }
            } else {
                match c {
                    b'"' if self.depth > 0 => self.string = true,
                    b'{' => {
                        if self.depth == 0 {
                            self.start = self.scan;
                        }
                        self.depth += 1;
                    }
                    b'}' if self.depth > 0 => {
                        self.depth -= 1;
                        if self.depth == 0
                            && let Ok(v) = serde_json::from_str::<Value>(&self.buf[self.start..=self.scan])
                        {
                            collect(v, &mut out);
                        }
                    }
                    _ => {}
                }
            }
            self.scan += 1;
        }
        out
    }

    /// 是否正停在一个未写完的对象中间。
    pub fn open(&self) -> bool {
        self.depth > 0
    }
}

fn collect(v: Value, out: &mut Vec<(String, Value)>) {
    let Value::Object(mut m) = v else { return };
    let name = ["do", "name", "tool"].iter().find_map(|k| {
        let n = m.get(*k)?.as_str()?.to_string();
        m.remove(*k);
        Some(n)
    });
    let nested = m.get("arguments").filter(|a| a.is_object()).cloned();
    if let Some(steps) = m.get("steps").and_then(Value::as_array).or_else(|| nested.as_ref()?.get("steps")?.as_array()) {
        if name.as_deref().is_none_or(|n| n == "act") {
            steps.clone().into_iter().for_each(|s| collect(s, out));
            return;
        }
    }
    if let Some(name) = name.filter(|n| !n.is_empty()) {
        out.push((name, normalize(nested.unwrap_or(Value::Object(m)))));
    }
}

/// 11B 模型没有原生工具调用，常把数字和布尔写成字符串或小数（`"element":"3"`、`"sensitive":"true"`）。
/// 执行层按类型读取，不归一化会丢参数；`sensitive` 读不出来还会绕过确认，所以除明确的“否”外一律按敏感处理。
fn normalize(mut args: Value) -> Value {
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

/// 模型控制符不进日志和界面。
pub fn clean(text: &str) -> String {
    ["<|silence|>", "<|round_start|>", "<|round_end|>", "<|im_end|>"].iter().fold(text.to_string(), |t, k| t.replace(k, ""))
}

/// 这个调用能否在回复还没写完时就执行。按坐标点击可能触发放大复核（要占用同一条会话），留到写完后执行。
pub fn can_run_early(name: &str, a: &Value) -> bool {
    !matches!(name, "click" | "hover" | "type_text" | "drag" | "scroll") || a["element"].as_u64().is_some_and(|i| i > 0) || (a["x"].is_null() && a["from_x"].is_null() && name != "drag")
}

// ── 提示词编排 ──
/// 工具表压缩成一行一个签名（必填项带 *）。
pub fn tool_sheet(tools: &[Value]) -> String {
    let mut out = String::new();
    for t in tools {
        let f = &t["function"];
        let name = f["name"].as_str().unwrap_or("");
        if name == "act" {
            continue;
        }
        let required: Vec<&str> = f["parameters"]["required"].as_array().map(|r| r.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        let params: Vec<String> = f["parameters"]["properties"]
            .as_object()
            .map(|p| p.keys().map(|k| if required.contains(&k.as_str()) { format!("{k}*") } else { k.clone() }).collect())
            .unwrap_or_default();
        let about = f["description"].as_str().unwrap_or("").split(['.', ';']).next().unwrap_or("");
        out += &format!("{name}({}) - {about}\n", params.join(","));
    }
    out
}

fn text_of(m: &Value) -> String {
    match &m["content"] {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// 消息里最后一张图片的 base64（放大图、复核裁剪图）。
pub fn last_image(m: &Value) -> Option<String> {
    m["content"].as_array()?.iter().rev().find_map(|p| Some(p["image_url"]["url"].as_str()?.split_once(";base64,")?.1.to_string()))
}

/// 会话身份：系统提示 + 第一条用户消息里的时间行与任务行（历史被压缩改写后仍不变）。变了就换新会话。
pub fn conversation_key(messages: &[Value]) -> u64 {
    let first = messages.iter().find(|m| m["role"] == "user").map(text_of).unwrap_or_default();
    let head = first.lines().enumerate().filter(|(i, l)| *i == 0 || l.starts_with("[Current task]")).map(|(_, l)| l).collect::<Vec<_>>().join("\n");
    let system = messages.first().map(text_of).unwrap_or_default();
    system.bytes().chain(head.bytes()).fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// `fresh`：新会话发全部历史与工具表；否则只发上一次回答之后的新消息。
pub fn compose(messages: &[Value], tools: &[Value], fresh: bool) -> String {
    let start = if fresh { 0 } else { messages.iter().rposition(|m| m["role"] == "assistant").map_or(0, |i| i + 1) };
    let mut out = String::new();
    for (i, m) in messages.iter().enumerate().skip(start) {
        let text = text_of(m);
        match m["role"].as_str().unwrap_or("") {
            "system" => {
                out += &text;
                if !tools.is_empty() {
                    out += &format!("\n[Tools]\n{}", tool_sheet(tools));
                }
            }
            "assistant" => {
                for c in m["tool_calls"].as_array().into_iter().flatten() {
                    out += &format!("[You did] {} {}\n", c["function"]["name"].as_str().unwrap_or(""), c["function"]["arguments"].as_str().unwrap_or(""));
                }
            }
            "tool" => out += &format!("[Result] {}\n", crate::text::cut(&text, 4000)),
            _ => {
                let limit = if i + 1 == messages.len() || text.contains("[Current task]") { 24_000 } else { 3000 };
                out += &crate::text::cut(&text, limit);
                out.push('\n');
            }
        }
        out.push('\n');
    }
    if !tools.is_empty() {
        out += "Look at the newest video frames, then reply ONLY with the next actions, one JSON object per line, e.g. {\"do\":\"click\",\"element\":3,\"target\":\"Save\"}. When the screen shows the task is complete reply {\"do\":\"task_done\",\"summary\":\"...\",\"success\":true}.";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(o: &Out) -> String {
        match o {
            Out::Text(t) => serde_json::from_str::<Value>(t).unwrap()["type"].as_str().unwrap().into(),
            Out::Binary(_) => "binary".into(),
        }
    }

    /// 按官方事件顺序走一整轮。
    #[test]
    fn full_turn_follows_protocol() {
        let mut d = Driver::new(512);
        assert_eq!(kind(&d.on_message(r#"{"type":"session.created"}"#).0[0]), "session.configure");
        assert!(!d.wants_frame(0, true, 4));
        assert_eq!(d.on_message(r#"{"type":"session.ready"}"#).1, vec![Ev::Ready]);
        d.ask("open notepad".into());
        assert!(d.wants_frame(0, false, 4));
        assert_eq!(kind(&d.frame(0, vec![1])[0]), "input.frame");
        assert!(!d.wants_frame(10_000, true, 4), "one frame in flight");
        assert_eq!(kind(&d.on_message(r#"{"type":"input.frame.ready","seq_no":0}"#).0[0]), "binary");
        let (out, _) = d.on_message(r#"{"type":"input.frame.accepted","seq_no":0}"#);
        assert_eq!(kind(&out[0]), "input.prompt");
        assert!(out[0] != Out::Binary(vec![]) && matches!(&out[0], Out::Text(t) if t.contains("\"seq_no\":1")));
        // 旧回合的增量不能混进来
        assert!(d.on_message(r#"{"type":"response.text.delta","delta":"old","turn_id":0}"#).1.is_empty());
        d.on_message(r#"{"type":"input.prompt.accepted","seq_no":1}"#);
        assert!(d.wants_frame(1, false, 4), "answer needs a later frame");
        let f = d.frame(5, vec![2]);
        assert!(matches!(&f[0], Out::Text(t) if t.contains("\"seq_no\":2")));
        d.on_message(r#"{"type":"input.prompt.processed","seq_no":1,"turn_id":1}"#);
        assert!(d.on_message(r#"{"type":"response.text.delta","delta":"old","turn_id":0}"#).1.is_empty());
        assert_eq!(d.on_message(r#"{"type":"response.text.delta","delta":"hi","turn_id":1}"#).1, vec![Ev::Delta("hi".into())]);
        let (_, ev) = d.on_message(r#"{"type":"response.done","turn_id":1,"usage":{"cumulative":{"total_tokens":137,"vision_tokens":120,"text_input_tokens":9,"text_output_tokens":8,"text_tokens":17}}}"#);
        assert_eq!(ev, vec![Ev::Usage { total: 137, input: 129, output: 8 }, Ev::End]);
        assert_eq!(d.context_tokens, 17);
    }

    #[test]
    fn frames_pace_and_backpressure() {
        let mut d = Driver::new(64);
        d.on_message(r#"{"type":"session.ready"}"#);
        d.frame(1000, vec![1]);
        d.on_message(r#"{"type":"input.frame.ready"}"#);
        d.on_message(r#"{"type":"input.frame.accepted","pending_events":0}"#);
        assert!(!d.wants_frame(1100, true, 4));
        assert!(d.wants_frame(1250, true, 4));
        assert!(!d.wants_frame(1250, false, 4));
        assert!(d.wants_frame(2000, false, 4));
        d.on_message(r#"{"type":"input.frame.processed","pending_events":3}"#);
        assert!(!d.wants_frame(9000, true, 4));
        d.on_message(r#"{"type":"error","message":"rate limited"}"#);
        assert!(d.closed);
    }

    #[test]
    fn re_asking_never_desyncs_sequence_numbers() {
        let mut d = Driver::new(64);
        d.on_message(r#"{"type":"session.ready"}"#);
        d.frame(0, vec![1]);
        d.ask("first".into());
        d.on_message(r#"{"type":"input.frame.ready"}"#);
        assert!(d.on_message(r#"{"type":"input.frame.accepted"}"#).0.is_empty(), "a frame captured before the question is not enough");
        d.frame(10, vec![2]);
        d.on_message(r#"{"type":"input.frame.ready"}"#);
        assert_eq!(kind(&d.on_message(r#"{"type":"input.frame.accepted"}"#).0[0]), "input.prompt");
        d.ask("second".into());
        assert!(!d.wants_frame(2000, true, 4), "prompt not acknowledged yet");
        d.on_message(r#"{"type":"input.prompt.accepted","seq_no":2}"#);
        assert!(matches!(&d.frame(2001, vec![3])[0], Out::Text(t) if t.contains("\"seq_no\":3")));
    }

    #[test]
    fn actions_stream_one_by_one() {
        let mut a = Actions::default();
        assert!(a.feed("Sure.\n{\"do\":\"open_app\",\"tar").is_empty());
        assert!(a.open());
        let first = a.feed("get\":\"notepad\"}\n{\"do\":\"type_text\",\"text\":\"a } { \\\" 中文\"}");
        assert_eq!(first.len(), 2);
        assert_eq!(first[0], ("open_app".into(), json!({ "target": "notepad" })));
        assert_eq!(first[1].1["text"], "a } { \" 中文");
        let act = a.feed(r#"{"do":"act","steps":[{"do":"wait","ms":5}]} {"name":"observe","arguments":{}}"#);
        assert_eq!(act.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["wait", "observe"]);
    }

    /// 按给定往返时延跑 10 秒，返回服务端接受的帧数。`jitter`：调用方的轮询周期。
    fn stream_for_10s(rtt: u64, poll: u64) -> u64 {
        let mut d = Driver::new(64);
        d.on_message(r#"{"type":"session.ready"}"#);
        let mut inbox: Option<(u64, &str)> = None;
        for now in 0..10_000u64 {
            if let Some((at, m)) = inbox && now >= at {
                inbox = None;
                if !d.on_message(m).0.is_empty() {
                    inbox = Some((now + rtt, r#"{"type":"input.frame.accepted","pending_events":0}"#));
                }
            }
            if now % poll == 0 && d.wants_frame(now, true, 10) {
                d.frame(now, vec![1]);
                inbox = Some((now + rtt, r#"{"type":"input.frame.ready"}"#));
            }
        }
        d.frames
    }

    #[test]
    fn steady_ten_fps_when_two_round_trips_fit_in_100ms() {
        for (rtt, poll) in [(1, 1), (20, 1), (45, 1), (30, 4), (30, 7)] {
            let n = stream_for_10s(rtt, poll);
            assert!((99..=101).contains(&n), "rtt {rtt} poll {poll}: {n}");
        }
        // 协议每帧要两次往返：往返 80 ms 时上限约 6 帧/秒，任何客户端都一样
        assert!((60..=64).contains(&stream_for_10s(80, 1)));
    }

    #[test]
    fn model_argument_types_are_normalized() {
        let got = Actions::default().feed(r##"{"do":"click","element":"#3","sensitive":"true","target":"7"} {"do":"wait","ms":500.0} {"do":"type_text","text":"12","press_enter":"false","sensitive":"no"}"##);
        assert_eq!(got[0].1, json!({ "element": 3, "sensitive": true, "target": "7" }));
        assert_eq!(got[1].1, json!({ "ms": 500 }));
        assert_eq!(got[2].1, json!({ "text": "12", "press_enter": false, "sensitive": false }));
        assert!(crate::text::risk("click", &got[0].1, "smart", "").is_some());
    }

    #[test]
    fn early_execution_rule() {
        assert!(can_run_early("click", &json!({ "element": 2 })));
        assert!(!can_run_early("click", &json!({ "x": 10, "y": 10 })));
        assert!(can_run_early("type_text", &json!({ "text": "hi" })));
        assert!(!can_run_early("drag", &json!({ "from_element": 1 })));
        assert!(can_run_early("press_keys", &json!({ "keys": ["enter"] })));
    }

    #[test]
    fn prompt_is_incremental() {
        let tools = vec![json!({ "function": { "name": "click", "description": "Click. More", "parameters": { "properties": { "element": {}, "target": {} }, "required": ["target"] } } })];
        let m = vec![
            json!({ "role": "system", "content": "RULES" }),
            json!({ "role": "user", "content": "[Current task] x\n[Current observation] 1" }),
            json!({ "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": "click", "arguments": "{}" } }] }),
            json!({ "role": "tool", "content": "Clicked" }),
            json!({ "role": "user", "content": [{ "type": "text", "text": "[Current observation] 2" }] }),
        ];
        let full = compose(&m, &tools, true);
        assert!(full.contains("RULES") && full.contains("click(element,target*)") && full.contains("observation] 1"));
        let next = compose(&m, &tools, false);
        assert!(!next.contains("RULES") && next.contains("[Result] Clicked") && next.contains("observation] 2"));
        let mut other = m.clone();
        other[4] = json!({ "role": "user", "content": "[Current observation] 3" });
        assert_eq!(conversation_key(&m), conversation_key(&other));
        other[1] = json!({ "role": "user", "content": "[Current task] x\n[Memory #M1] digest" });
        assert_eq!(conversation_key(&m), conversation_key(&other), "compaction keeps the session");
        other[1] = json!({ "role": "user", "content": "[Current task] y" });
        assert_ne!(conversation_key(&m), conversation_key(&other));
    }
}
