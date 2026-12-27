//! 翻译官链路的状态机（Qwen3.8-Omni-Flash-Realtime）。纯逻辑：时间由调用方给出，网络由调用方执行。
//! Windows 程序与浏览器模拟器编译的是同一份代码。
//!
//! - 画面持续送入缓冲区，不因为模型正在回复而停顿；
//! - `report_screen` 的参数一写完就交出结论，不等整条回复结束；
//! - 新的提问到来时，还没出结论的旧回复立即取消（只看最新画面）；
//! - 会话历史越长回复越慢：提问若干次或明显变慢后请求备用会话，空闲时切换。
use serde_json::{Value, json};

/// 两次提问之间最多先送这么多帧（提问时还会补上最新一帧）。
pub const MAX_BUFFERED: usize = 10;

/// 缓冲区越满，送帧越稀：前 4 帧按设定帧率，之后 3 帧间隔翻倍，最后 3 帧间隔 4 倍。
/// 执行官思考很久时翻译官仍能持续看到变化（2 fps 时约 11 秒，原来约 3 秒），总量依然有上限。
pub fn spacing(buffered: usize) -> u64 {
    match buffered {
        0..=3 => 1,
        4..=6 => 2,
        _ => 4,
    }
}

/// “屏幕一变就看”的本地判定：与上一次**送出**的画面比较，缓慢累积的变化也不会漏掉。
pub struct FrameGate {
    gap_ms: u64,
    last: Option<(u64, Vec<u8>)>,
}

impl FrameGate {
    /// 480×300 缩略图上约 9 个像素：2560 屏上的勾选框（缩小后约 12–16 像素）能看到。
    /// 较粗的文本光标有时也会触发，代价有上限（每次提问最多 `MAX_BUFFERED` 帧）。
    pub const CHANGE: f64 = 0.00006;
    /// 画面静止时的保活间隔。
    pub const HEARTBEAT_MS: u64 = 5000;

    pub fn new(gap_ms: u64) -> Self {
        FrameGate { gap_ms, last: None }
    }
    /// 距上次送出是否已满帧间隔。
    pub fn ready(&self, now: u64) -> bool {
        self.last.as_ref().is_none_or(|(t, _)| now.saturating_sub(*t) >= self.gap_ms)
    }
    pub fn heartbeat_due(&self, now: u64) -> bool {
        self.last.as_ref().is_some_and(|(t, _)| now.saturating_sub(*t) > Self::HEARTBEAT_MS)
    }
    /// 这张缩略图（BGRA）要不要送给翻译官。返回 true 时记为已送出。
    pub fn offer(&mut self, now: u64, small: &[u8]) -> bool {
        if !self.ready(now) {
            return false;
        }
        let send = self.heartbeat_due(now)
            || self.last.as_ref().is_none_or(|(_, previous)| {
                let ratio = crate::image::change_ratio(previous, small, 24);
                // 负数 = 尺寸变了（分辨率切换），当然要看
                !(0.0..=Self::CHANGE).contains(&ratio)
            });
        if send {
            self.last = Some((now, small.to_vec()));
        }
        send
    }
}
/// 同一会话提问这么多次后换新会话。
pub const ROTATE_AFTER: u32 = 8;
/// 单次回复超过这个耗时也换新会话（毫秒）。
pub const SLOW_MS: u64 = 3000;
pub const REPLY_TIMEOUT_MS: u64 = 20_000;
pub const CANCEL_TIMEOUT_MS: u64 = 2_000;

#[derive(Debug, Default, Clone)]
pub struct Answer {
    /// (call_id, 工具名, 参数)
    pub calls: Vec<(String, String, Value)>,
    pub text: String,
    pub latency: u64,
    pub error: String,
}

impl Answer {
    pub fn failed(error: &str, latency: u64) -> Self {
        Answer { error: error.into(), latency, ..Default::default() }
    }
}

#[derive(Debug)]
pub enum Out {
    /// 发给服务端的一条事件
    Send(String),
    /// 交给第 `.0` 号提问的结果
    Reply(u64, Answer),
    /// 当前会话不可用，丢弃并重连
    Reconnect,
    /// 请在后台准备一个备用会话
    Standby,
}

pub enum Request {
    Ask { instructions: String, tools: Vec<Value> },
    /// 工具结果 (call_id, 输出)
    Resume { outputs: Vec<(String, String)> },
}

struct Active {
    id: u64,
    started: u64,
    answer: Answer,
    replied: bool,
    cancelled_at: Option<u64>,
}

#[derive(Default)]
pub struct Translator {
    /// 相邻两帧的最小间隔（毫秒）
    pub min_gap_ms: u64,
    latest: Option<String>,
    latest_sent: bool,
    buffered: usize,
    last_append: Option<u64>,
    active: Option<Active>,
    next: Option<(u64, Request)>,
    asks: u32,
    standby: bool,
    /// 上一条回复带有待回传结果的动作：此时不能换会话
    pinned: bool,
    /// 累计送出的帧数（统计用）
    pub frames_sent: u64,
}

pub fn session_update(instructions: &str, tools: &[Value], max_tokens: u32, transcription: Value) -> String {
    let mut s = json!({ "modalities": ["text"], "instructions": instructions, "turn_detection": null, "input_audio_transcription": transcription, "max_tokens": max_tokens, "temperature": 0.1 });
    if !tools.is_empty() {
        s["tools"] = json!(tools);
    }
    json!({ "type": "session.update", "session": s }).to_string()
}

/// `ms` 毫秒的静音（16 kHz 单声道 PCM16，Base64）。全零字节编码后全是 'A'。
pub fn silence_event(ms: usize) -> String {
    let bytes = ms * 32;
    let mut audio = "A".repeat((bytes * 4).div_ceil(3));
    while audio.len() % 4 != 0 {
        audio.push('=');
    }
    json!({ "type": "input_audio_buffer.append", "audio": audio }).to_string()
}

fn output_event(call_id: &str, output: &str) -> Out {
    Out::Send(json!({ "type": "conversation.item.create", "item": { "type": "function_call_output", "call_id": call_id, "output": output } }).to_string())
}

impl Translator {
    pub fn new(min_gap_ms: u64) -> Self {
        Translator { min_gap_ms, ..Default::default() }
    }

    pub fn busy(&self) -> bool {
        self.active.is_some()
    }

    /// 有提问在等重连后发出
    pub fn waiting(&self) -> bool {
        self.next.is_some()
    }

    fn append(&mut self, now: u64, out: &mut Vec<Out>) {
        let Some(frame) = &self.latest else { return };
        out.push(Out::Send(silence_event(100)));
        out.push(Out::Send(json!({ "type": "input_image_buffer.append", "image": frame }).to_string()));
        self.latest_sent = true;
        self.buffered += 1;
        self.frames_sent += 1;
        self.last_append = Some(now);
    }

    /// 新画面。到达帧率上限或缓冲区已满时只保留为“最新一帧”，提问时补发。
    pub fn frame(&mut self, now: u64, jpeg: String) -> Vec<Out> {
        self.latest = Some(jpeg);
        self.latest_sent = false;
        let mut out = Vec::new();
        if self.buffered < MAX_BUFFERED && self.last_append.is_none_or(|t| now.saturating_sub(t) >= self.min_gap_ms * spacing(self.buffered)) {
            self.append(now, &mut out);
        }
        out
    }

    pub fn request(&mut self, now: u64, id: u64, request: Request) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(active) = &mut self.active else {
            self.start(now, id, request, &mut out);
            return out;
        };
        if !active.replied {
            active.replied = true;
            active.cancelled_at = Some(now);
            out.push(Out::Reply(active.id, Answer::failed("superseded by a newer request", now - active.started)));
            out.push(Out::Send(r#"{"type":"response.cancel"}"#.into()));
        }
        if let Some((old, _)) = self.next.replace((id, request)) {
            out.push(Out::Reply(old, Answer::failed("superseded by a newer request", 0)));
        }
        out
    }

    fn start(&mut self, now: u64, id: u64, request: Request, out: &mut Vec<Out>) {
        match request {
            Request::Ask { instructions, tools } => {
                self.pinned = false;
                out.push(Out::Send(session_update(&instructions, &tools, 400, Value::Null)));
            }
            Request::Resume { outputs } => {
                for (call, output) in outputs {
                    out.push(output_event(&call, &output));
                }
            }
        }
        if !self.latest_sent && self.latest.is_some() {
            self.append(now, out);
        }
        // 提交空缓冲区会被服务端拒绝：至少要有一段静音和最新画面
        if self.buffered == 0 {
            match self.latest {
                Some(_) => self.append(now, out),
                None => out.push(Out::Send(silence_event(100))),
            }
        }
        out.push(Out::Send(r#"{"type":"input_audio_buffer.commit"}"#.into()));
        out.push(Out::Send(r#"{"type":"response.create"}"#.into()));
        self.buffered = 0;
        self.asks += 1;
        self.active = Some(Active { id, started: now, answer: Answer::default(), replied: false, cancelled_at: None });
    }

    fn start_next(&mut self, now: u64, out: &mut Vec<Out>) {
        if let Some((id, request)) = self.next.take() {
            self.start(now, id, request, out);
        }
    }

    pub fn server(&mut self, now: u64, v: &Value) -> Vec<Out> {
        let mut out = Vec::new();
        let kind = v["type"].as_str().unwrap_or("");
        if kind == "error" {
            let message = v["error"]["message"].as_str().unwrap_or("realtime error");
            let lower = message.to_lowercase();
            // 取消时回复恰好已经结束：不是故障
            if lower.contains("cancel") || lower.contains("no active response") {
                if self.active.as_ref().is_some_and(|a| a.cancelled_at.is_some()) {
                    self.active = None;
                    self.start_next(now, &mut out);
                }
                return out;
            }
            self.fail(now, message, &mut out);
            return out;
        }
        let Some(active) = &mut self.active else { return out };
        if active.cancelled_at.is_some() {
            if kind == "response.done" {
                self.active = None;
                self.start_next(now, &mut out);
            }
            return out;
        }
        match kind {
            "response.text.delta" | "response.audio_transcript.delta" => active.answer.text += v["delta"].as_str().unwrap_or(""),
            "response.function_call_arguments.done" => {
                let args = serde_json::from_str(v["arguments"].as_str().unwrap_or("{}")).unwrap_or(json!({}));
                let name = v["name"].as_str().unwrap_or("").to_string();
                let early = name == "report_screen" && !active.replied;
                active.answer.calls.push((v["call_id"].as_str().unwrap_or("").into(), name, args));
                if early {
                    active.replied = true;
                    active.answer.latency = now - active.started;
                    out.push(Out::Reply(active.id, active.answer.clone()));
                }
            }
            "response.done" => {
                let Some(mut active) = self.active.take() else { return out };
                active.answer.latency = now - active.started;
                for (call, name, _) in &active.answer.calls {
                    if name == "report_screen" || name == "finish" {
                        out.push(output_event(call, "ok"));
                    }
                }
                let finished = active.answer.calls.iter().any(|c| c.1 == "finish");
                self.pinned = !finished && active.answer.calls.iter().any(|c| c.1 != "report_screen");
                let slow = active.answer.latency > SLOW_MS;
                if !active.replied {
                    out.push(Out::Reply(active.id, active.answer));
                }
                if !self.standby && (self.asks >= ROTATE_AFTER || slow) {
                    self.standby = true;
                    out.push(Out::Standby);
                }
                self.start_next(now, &mut out);
            }
            _ => {}
        }
        out
    }

    fn fail(&mut self, now: u64, error: &str, out: &mut Vec<Out>) {
        if let Some(a) = self.active.take()
            && !a.replied
        {
            out.push(Out::Reply(a.id, Answer::failed(error, now - a.started)));
        }
        out.push(Out::Reconnect);
    }

    pub fn tick(&mut self, now: u64) -> Vec<Out> {
        let mut out = Vec::new();
        if let Some(a) = &self.active {
            if a.cancelled_at.is_some_and(|t| now.saturating_sub(t) > CANCEL_TIMEOUT_MS) {
                self.fail(now, "Omni did not cancel in time", &mut out);
            } else if now.saturating_sub(a.started) > REPLY_TIMEOUT_MS {
                self.fail(now, "Omni reply timed out", &mut out);
            }
        }
        out
    }

    /// 备用会话能否在此刻接管。
    pub fn can_swap(&self) -> bool {
        self.standby && self.active.is_none() && !self.pinned
    }

    /// 已换到一个全新的会话（主动切换或断线重连）。
    pub fn connected(&mut self, now: u64) -> Vec<Out> {
        self.active = None;
        self.buffered = 0;
        self.last_append = None;
        self.latest_sent = false;
        self.asks = 0;
        self.standby = false;
        self.pinned = false;
        let mut out = Vec::new();
        self.start_next(now, &mut out);
        out
    }

    /// 备用会话没建起来：下次回复结束后再试。
    pub fn standby_failed(&mut self) {
        self.standby = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(out: &[Out]) -> Vec<String> {
        out.iter()
            .filter_map(|o| match o {
                Out::Send(s) => serde_json::from_str::<Value>(s).ok().and_then(|v| v["type"].as_str().map(String::from)),
                _ => None,
            })
            .collect()
    }
    fn ask() -> Request {
        Request::Ask { instructions: "watch".into(), tools: vec![] }
    }
    fn report(id: &str) -> Value {
        json!({ "type": "response.function_call_arguments.done", "call_id": id, "name": "report_screen", "arguments": "{\"state\":\"ready\",\"outcome\":\"succeeded\"}" })
    }
    fn done() -> Value {
        json!({ "type": "response.done" })
    }
    fn replies(out: &[Out]) -> Vec<(u64, String)> {
        out.iter().filter_map(|o| if let Out::Reply(id, a) = o { Some((*id, a.error.clone())) } else { None }).collect()
    }

    #[test]
    fn silence_is_valid_base64_of_zero_bytes() {
        let v: Value = serde_json::from_str(&silence_event(100)).unwrap();
        let a = v["audio"].as_str().unwrap();
        assert_eq!(a.len(), 4268);
        assert!(a.ends_with("A="));
        assert_eq!(a.len() / 4 * 3 - 1, 3200);
    }

    #[test]
    fn stream_is_rate_limited_and_bounded() {
        let mut t = Translator::new(500);
        let mut appended = 0;
        for i in 0..300u64 {
            appended += sent(&t.frame(i * 100, "f".into())).iter().filter(|k| *k == "input_image_buffer.append").count();
        }
        assert_eq!(appended, MAX_BUFFERED);
    }

    #[test]
    fn translator_keeps_seeing_changes_during_a_long_think() {
        let mut t = Translator::new(500);
        let times: Vec<u64> = (0..200u64).map(|i| i * 100).filter(|&now| sent(&t.frame(now, "f".into())).iter().any(|k| k == "input_image_buffer.append")).collect();
        assert_eq!(times, [0, 500, 1000, 1500, 2500, 3500, 4500, 6500, 8500, 10500]);
    }

    #[test]
    fn gate_sends_small_changes_and_resolution_switches() {
        let mut g = FrameGate::new(250);
        let still = vec![0u8; 480 * 300 * 4];
        assert!(g.offer(0, &still), "first frame");
        assert!(!g.offer(1000, &still), "unchanged");
        // 一个 6×6 的勾选框（0.025%）
        let mut ticked = still.clone();
        for y in 0..6 {
            ticked[y * 480 * 4..y * 480 * 4 + 24].fill(255);
        }
        let mut tiny = still.clone();
        for y in 0..4 {
            tiny[y * 480 * 4..y * 480 * 4 + 16].fill(255);
        }
        let mut g2 = FrameGate::new(250);
        g2.offer(0, &still);
        assert!(g2.offer(300, &tiny), "a 4x4 change on the thumbnail is seen");
        assert!(!g.offer(100, &ticked), "frame-rate cap");
        assert!(g.offer(1100, &ticked), "small change is seen");
        assert!(g.offer(1500, &still[..400 * 4]), "size change");
        assert!(g.offer(1500 + FrameGate::HEARTBEAT_MS + 1, &still[..400 * 4]), "heartbeat");
    }

    #[test]
    fn frames_keep_flowing_while_a_reply_is_generating() {
        let mut t = Translator::new(100);
        t.request(0, 1, ask());
        assert!(t.busy());
        assert!(sent(&t.frame(200, "new".into())).contains(&"input_image_buffer.append".to_string()));
    }

    #[test]
    fn verdict_is_delivered_before_the_reply_ends() {
        let mut t = Translator::new(0);
        t.frame(0, "f".into());
        let out = t.request(10, 7, ask());
        assert_eq!(sent(&out), ["session.update", "input_audio_buffer.commit", "response.create"]);
        assert_eq!(replies(&t.server(300, &report("c1"))), [(7, String::new())]);
        let out = t.server(900, &done());
        assert!(replies(&out).is_empty());
        assert_eq!(sent(&out), ["conversation.item.create"]);
    }

    #[test]
    fn newer_question_cancels_the_stale_one() {
        let mut t = Translator::new(0);
        t.frame(0, "f".into());
        t.request(0, 1, ask());
        let out = t.request(100, 2, ask());
        assert_eq!(replies(&out)[0].0, 1);
        assert_eq!(sent(&out), ["response.cancel"]);
        // 旧回复的残余事件不能算到新提问头上
        assert!(replies(&t.server(150, &report("old"))).is_empty());
        let out = t.server(200, &done());
        assert!(sent(&out).contains(&"response.create".to_string()));
        assert_eq!(replies(&t.server(400, &report("new")))[0].0, 2);
    }

    #[test]
    fn rotates_after_many_questions_but_not_mid_action() {
        let mut t = Translator::new(0);
        t.frame(0, "f".into());
        let mut wanted = 0;
        for i in 0..ROTATE_AFTER as u64 {
            t.request(i * 100, i, ask());
            t.server(i * 100 + 10, &report("c"));
            wanted += t.server(i * 100 + 20, &done()).iter().filter(|o| matches!(o, Out::Standby)).count();
        }
        assert_eq!(wanted, 1);
        assert!(t.can_swap());
        t.request(2000, 99, ask());
        t.server(2010, &json!({ "type": "response.function_call_arguments.done", "call_id": "a", "name": "click", "arguments": "{}" }));
        t.server(2020, &done());
        assert!(!t.can_swap(), "tool output still has to be returned on this session");
    }

    #[test]
    fn timeouts_and_errors_reconnect() {
        let mut t = Translator::new(0);
        t.request(0, 1, ask());
        let out = t.tick(REPLY_TIMEOUT_MS + 1);
        assert!(out.iter().any(|o| matches!(o, Out::Reconnect)));
        assert!(!replies(&out)[0].1.is_empty());
        t.request(0, 2, ask());
        assert!(t.server(5, &json!({ "type": "error", "error": { "message": "boom" } })).iter().any(|o| matches!(o, Out::Reconnect)));
        assert!(!t.busy());
    }
}
