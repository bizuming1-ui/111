//! 浏览器里的“按住空格说话”演练：手势、省钱调度、计费与协议消息全部来自 nimbus-core，
//! 与 exe 是同一份代码。网络往返时间是假设值（浏览器里没有真实的 MOSS 连接）。
use nimbus_core::moss::{self, Act, Governor, Meter};
use nimbus_core::talk::{Action, Gesture, Mode};
use nimbus_core::text;
use serde_json::{Value, json};
use std::sync::Mutex;

/// 模拟“握手 + 配置”完成所需时间。
const ASSUMED_CONNECT_MS: u64 = 600;

struct Live {
    gesture: Gesture,
    governor: Governor,
    meter: Meter,
    ready_at: Option<u64>,
    log: Vec<Value>,
}

impl Live {
    fn new(idle: u64, limit: f64) -> Self {
        Live { gesture: Gesture::default(), governor: Governor::new(idle, limit), meter: Meter::default(), ready_at: None, log: Vec::new() }
    }

    fn note(&mut self, now: u64, kind: &str, text: impl Into<String>) {
        self.log.push(json!({ "t": now, "kind": kind, "text": text.into() }));
    }

    fn apply(&mut self, now: u64, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Connect => {
                    self.note(now, "net", format!("CONNECT {}", moss::URL));
                    self.note(now, "send", moss::attach());
                    self.ready_at = Some(now + ASSUMED_CONNECT_MS);
                }
                Act::VideoOn => {
                    self.meter.video(now, true);
                    self.note(now, "send", moss::video_state(true));
                }
                Act::VideoOff => {
                    self.meter.video(now, false);
                    self.note(now, "send", moss::video_state(false));
                }
                Act::Disconnect => {
                    self.meter.stop(now);
                    self.ready_at = None;
                    self.note(now, "send", moss::close());
                }
                Act::OverBudget => self.note(now, "warn", "Daily credit cap reached"),
            }
        }
    }

    fn used(&self, now: u64) -> f64 {
        self.meter.credits(now)
    }

    fn talk(&mut self, now: u64, actions: &[Action]) {
        for action in actions {
            match action {
                Action::Start => {
                    self.note(now, "talk", "Talk start: microphone on");
                    let acts = self.governor.talk_down(now, self.used(now));
                    self.apply(now, acts);
                }
                Action::End => {
                    self.note(now, "talk", "Talk end: microphone off");
                    self.governor.talk_up(now);
                }
                Action::TapSpace => self.note(now, "key", "space typed normally"),
                Action::PressKey(k) => self.note(now, "key", format!("held key {k} replayed in order")),
            }
        }
    }

    fn tick(&mut self, now: u64) {
        let started = self.gesture.tick(now);
        self.talk(now, &started);
        if self.ready_at.is_some_and(|t| now >= t) {
            self.ready_at = None;
            self.meter.attached(now);
            self.note(now, "recv", format!("session_attached (assumed after {ASSUMED_CONNECT_MS} ms)"));
            self.note(now, "send", moss::media_mode());
            self.note(now, "send", moss::media_configure(1280, 10));
            self.governor.attached(true);
        }
        let acts = self.governor.tick(now, self.used(now));
        self.apply(now, acts);
    }

    fn view(&mut self, now: u64, swallow: bool) -> Value {
        let g = &self.governor;
        let state = if !g.open { "off" } else if g.ready { "live" } else { "connecting" };
        json!({ "swallow": swallow, "state": state, "talking": g.talking, "video": g.video, "task": g.task, "credits": self.meter.credits(now),
            "voiceMs": self.meter.voice_ms, "videoMs": self.meter.video_ms, "log": std::mem::take(&mut self.log) })
    }
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

pub fn handle(v: &Value) -> Value {
    let now = v["now"].as_f64().unwrap_or(0.0) as u64;
    let mut slot = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    if v["op"] == "live_reset" {
        *slot = None;
    }
    let live = slot.get_or_insert_with(|| Live::new(v["idle"].as_u64().unwrap_or(8_000), v["limit"].as_f64().unwrap_or(300.0)));
    let mut swallow = false;
    match v["op"].as_str().unwrap_or("") {
        "live_key" => {
            let mode = Mode::parse(v["mode"].as_str().unwrap_or("space"));
            let out = live.gesture.key(mode, now, v["vk"].as_u64().unwrap_or(0) as u16, v["down"] == true, v["ctrl"] == true, v["other"] == true);
            swallow = out.swallow;
            live.talk(now, &out.actions);
        }
        "live_task" => {
            let running = v["running"] == true;
            live.governor.task(now, running);
            live.note(now, "task", if running { "task running" } else { "task finished" });
        }
        "live_say" => {
            let said = v["text"].as_str().unwrap_or("").trim();
            match text::instant(said) {
                Some((name, args)) => live.note(now, "route", format!("local instant command (no model): {name} {args} · confirm: {}", text::risk(name, &args, "smart", "").unwrap_or("not needed"))),
                None => live.note(now, "route", format!("run_task → executor model + precision pipeline: {said}")),
            }
        }
        _ => {}
    }
    live.tick(now);
    live.view(now, swallow)
}
