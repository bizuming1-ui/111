//! MOSS-Live-1.1 会话线程：按空格才连接，任务期间推送屏幕视频流，闲置即断开。
//! 协议、计量与调度在 `nimbus_core::moss`，这里只接网络、麦克风、编码器与线程。
use crate::audio::{Mic, Speaker};
use crate::config::{self, Config};
use crate::encoder::VideoEncoder;
use crate::net::Socket;
use crate::omni::{Answer, Cmd, Link};
use nimbus_core::moss::{self, Act, Event, Governor, Meter};
use nimbus_core::translator::Request;
use serde_json::{Value, json};
use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub enum Msg {
    Talk(bool),
    Task(bool),
    /// 任务停下等用户确认 / 已继续
    Pause(bool),
    /// 朗读一句话（结果、确认提示）
    Say(String),
    Shutdown,
}

pub enum HostCall {
    Run(String),
    Stop,
}

pub type Host = Arc<dyn Fn(HostCall) -> String + Send + Sync>;

#[derive(Default, Clone)]
pub struct Status {
    pub state: &'static str,
    pub talking: bool,
    pub video: bool,
    pub heard: String,
    pub said: String,
    pub error: String,
    pub session_credits: f64,
    pub today_credits: f64,
    pub frames: u64,
}

pub struct Moss {
    tx: Sender<Msg>,
    link: Link,
    status: Arc<Mutex<Status>>,
}

static MOSS: OnceLock<Moss> = OnceLock::new();

pub fn get() -> Option<&'static Moss> {
    MOSS.get()
}

pub fn send(msg: Msg) {
    if let Some(m) = MOSS.get() {
        let _ = m.tx.send(msg);
    }
}

impl Moss {
    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    /// 执行官用它做动作后验证（接口与 Omni 翻译官相同）。
    pub fn link(&self) -> Link {
        self.link.clone()
    }
}

pub fn start(host: Host) {
    MOSS.get_or_init(|| {
        let (tx, rx) = channel();
        let (link, asks) = Link::channel("moss".into());
        let status = Arc::new(Mutex::new(Status { state: "off", today_credits: today_credits(), ..Default::default() }));
        let shared = status.clone();
        std::thread::spawn(move || Worker::new(host, shared).run(rx, asks));
        Moss { tx, link, status }
    });
}

// ── 当日用量（本机估算，断开时以官方回执校正） ──
fn usage_path() -> std::path::PathBuf {
    config::home().join("moss-usage.json")
}

fn day() -> String {
    crate::win::local_time("iso").chars().take(10).collect()
}

fn today_credits() -> f64 {
    std::fs::read_to_string(usage_path())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["day"] == day().as_str())
        .and_then(|v| v["credits"].as_f64())
        .unwrap_or(0.0)
}

fn add_credits(amount: f64) -> f64 {
    let total = today_credits() + amount;
    let _ = std::fs::write(usage_path(), json!({ "day": day(), "credits": total }).to_string());
    total
}

struct Session {
    sock: Socket,
    meter: Meter,
    attached_at: Option<Instant>,
    /// 已发出的上行样本数，同时是视频时间戳
    samples: u64,
    configured: bool,
    /// 已收到视频协商结果（成功或失败）
    negotiated: bool,
    media: Option<u32>,
    encoder: Option<VideoEncoder>,
    fps: u32,
}

struct Worker {
    host: Host,
    status: Arc<Mutex<Status>>,
    clock: Instant,
    governor: Governor,
    config: Config,
    session: Option<Session>,
    connecting: Option<Receiver<Result<Socket, String>>>,
    mic: Option<Mic>,
    mic_off_at: Option<Instant>,
    audio: VecDeque<i16>,
    speaker: Option<Speaker>,
    silent_runs: HashSet<String>,
    muted: bool,
    calls: HashSet<String>,
    /// 本次按键说的话是否已经交给执行器（避免本地快捷指令与模型重复执行）
    handled: bool,
    verify: Option<(Sender<Answer>, Instant, String)>,
    verify_id: u64,
    next_frame: Instant,
    last_frame: Instant,
    last_generation: Option<u64>,
    force_key: bool,
}

impl Worker {
    fn new(host: Host, status: Arc<Mutex<Status>>) -> Self {
        let now = Instant::now();
        Worker {
            host, status, clock: now, governor: Governor::new(8_000, 0.0), config: Config::default(), session: None, connecting: None, mic: None, mic_off_at: None,
            audio: VecDeque::new(), speaker: None, silent_runs: HashSet::new(), muted: false, calls: HashSet::new(), handled: false, verify: None, verify_id: 0,
            next_frame: now, last_frame: now, last_generation: None, force_key: true,
        }
    }

    fn now(&self) -> u64 {
        self.clock.elapsed().as_millis() as u64
    }

    fn set(&self, f: impl FnOnce(&mut Status)) {
        f(&mut self.status.lock().unwrap_or_else(|e| e.into_inner()));
    }

    fn fail(&self, error: &str) {
        let text = error.to_string();
        self.set(|s| s.error = text);
    }

    fn used(&self) -> f64 {
        let live = self.session.as_ref().map_or(0.0, |s| s.meter.credits(self.now()));
        self.status.lock().unwrap_or_else(|e| e.into_inner()).today_credits + live
    }

    fn run(mut self, rx: Receiver<Msg>, asks: Receiver<Cmd>) {
        loop {
            let busy = self.session.is_some() || self.connecting.is_some() || self.mic.is_some();
            match rx.recv_timeout(Duration::from_millis(if busy { 8 } else { 100 })) {
                Ok(Msg::Shutdown) => break,
                Ok(msg) => self.message(msg),
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => {}
            }
            while let Ok(cmd) = asks.try_recv() {
                self.ask(cmd);
            }
            self.connected();
            self.receive();
            self.microphone();
            self.uplink_audio();
            self.uplink_video();
            if self.verify.as_ref().is_some_and(|v| v.1.elapsed() > Duration::from_secs(8)) && let Some((tx, _, _)) = self.verify.take() {
                let _ = tx.send(Answer::failed("MOSS verification timed out", 8000));
            }
            let (now, used) = (self.now(), self.used());
            let acts = self.governor.tick(now, used);
            self.apply(acts);
            let live = self.session.as_ref().map_or(0.0, |s| s.meter.credits(now));
            let state = if self.session.as_ref().is_some_and(|s| s.attached_at.is_some()) { "live" } else if self.governor.open { "connecting" } else { "off" };
            let (talking, video) = (self.governor.talking, self.governor.video);
            self.set(|s| (s.state, s.talking, s.video, s.session_credits) = (state, talking, video, live));
        }
        self.disconnect();
    }

    fn message(&mut self, msg: Msg) {
        let now = self.now();
        match msg {
            Msg::Talk(true) => {
                if !self.governor.open {
                    self.config = Config::load();
                    let (task, paused) = (self.governor.task, self.governor.paused);
                    self.governor = Governor::new(self.config.int("mossIdleSec", 8).clamp(5, 120) as u64 * 1000, self.config.int("mossDailyCredits", 300).max(0) as f64);
                    (self.governor.task, self.governor.paused) = (task, paused);
                }
                if self.config.moss_key.is_empty() {
                    return self.fail("Enter your MOSS API Key in Settings (or set MOSS_API_KEY)");
                }
                self.set(|s| s.error.clear());
                self.handled = false;
                if let Some(sp) = &mut self.speaker {
                    sp.stop();
                }
                self.mic_off_at = None;
                if self.mic.is_none() {
                    match Mic::open() {
                        Ok(m) => self.mic = Some(m),
                        Err(e) => return self.fail(&e),
                    }
                }
                let used = self.used();
                let acts = self.governor.talk_down(now, used);
                self.apply(acts);
            }
            Msg::Talk(false) => {
                self.governor.talk_up(now);
                // 尾音多收 250 ms
                self.mic_off_at = Some(Instant::now() + Duration::from_millis(250));
            }
            Msg::Task(running) => {
                self.governor.task(now, running);
                if !running {
                    self.governor.paused = false;
                }
            }
            Msg::Pause(paused) => self.governor.pause(now, paused),
            Msg::Say(text) => {
                if self.config.flag("mossVoiceReply") {
                    self.text(&moss::say(&text));
                    self.governor.activity(now);
                }
            }
            Msg::Shutdown => {}
        }
    }

    fn text(&mut self, message: &str) {
        if let Some(s) = self.session.as_ref().filter(|s| s.attached_at.is_some())
            && let Err(e) = s.sock.send(message)
        {
            self.lost(&e);
        }
    }

    fn apply(&mut self, acts: Vec<Act>) {
        for act in acts {
            match act {
                Act::Connect => {
                    let (tx, rx) = channel();
                    let key = self.config.moss_key.clone();
                    let url = self.config.string("mossUrl", moss::URL);
                    // 连接在后台建立，麦克风同时开始缓存，开头的话不会丢
                    std::thread::spawn(move || {
                        let _ = tx.send(Socket::connect(&url, &key).and_then(|s| s.send(&moss::attach()).map(|()| s)));
                    });
                    self.connecting = Some(rx);
                }
                Act::VideoOn | Act::VideoOff => {
                    let on = act == Act::VideoOn;
                    let now = self.now();
                    if on && self.session.as_ref().is_some_and(|s| s.media.is_none()) {
                        continue;
                    }
                    self.text(&moss::video_state(on));
                    if let Some(s) = &mut self.session {
                        s.meter.video(now, on);
                    }
                    self.force_key = true;
                }
                Act::Disconnect => self.disconnect(),
                Act::OverBudget => {
                    self.mic = None;
                    self.audio.clear();
                    self.fail("Daily MOSS credit limit reached; raise it in Settings to continue");
                }
            }
        }
    }

    fn connected(&mut self) {
        let Some(rx) = &self.connecting else { return };
        match rx.try_recv() {
            Ok(Ok(sock)) => {
                self.connecting = None;
                if !self.governor.open {
                    return;
                }
                self.session = Some(Session { sock, meter: Meter::default(), attached_at: None, samples: 0, configured: false, negotiated: false, media: None, encoder: None, fps: 10 });
            }
            Ok(Err(e)) => {
                self.connecting = None;
                let hint = if e.contains("403") || e.contains("401") { "（MOSS API Key 无效或无权限）" } else { "" };
                self.lost(&format!("MOSS connection failed: {e}{hint}"));
            }
            Err(TryRecvError::Disconnected) => {
                self.connecting = None;
                self.lost("MOSS connection failed");
            }
            Err(TryRecvError::Empty) => {}
        }
    }

    fn receive(&mut self) {
        for _ in 0..256 {
            let Some(s) = &self.session else { return };
            match s.sock.recv_raw(Duration::ZERO) {
                Ok(Some((true, data))) => {
                    if !self.muted && self.config.flag("mossVoiceReply") {
                        if self.speaker.is_none() {
                            self.speaker = Speaker::open();
                        }
                        if let Some(sp) = &mut self.speaker {
                            sp.play(&data);
                        }
                    }
                }
                Ok(Some((false, data))) => self.event(moss::parse(&String::from_utf8_lossy(&data))),
                Ok(None) => return,
                Err(e) => return self.lost(&e),
            }
        }
    }

    fn event(&mut self, event: Event) {
        let now = self.now();
        match event {
            Event::Attached => {
                let long_side = self.config.int("mossLongSide", 1280).clamp(640, 1920) as u32;
                if let Some(s) = &mut self.session {
                    s.attached_at = Some(Instant::now());
                    s.meter.attached(now);
                }
                self.text(&moss::media_mode());
                self.text(&moss::media_configure(long_side, 10));
                self.text(&moss::session_update(&crate::omni::verify_tools()));
            }
            Event::Media { long_side, fps, error } => {
                let mut failure = (!error.is_empty()).then_some(error);
                if let Some(s) = &mut self.session {
                    s.fps = fps.clamp(1, 10);
                    s.media = long_side;
                    s.negotiated = true;
                    if let Some(side) = long_side {
                        match VideoEncoder::new(side, s.fps) {
                            Ok(e) => s.encoder = Some(e),
                            Err(e) => (s.media, failure) = (None, Some(e)),
                        }
                    }
                }
                if let Some(e) = failure {
                    self.fail(&format!("MOSS video unavailable: {e}"));
                }
                self.ready();
            }
            Event::Configured { error } => {
                if !error.is_empty() {
                    self.fail(&format!("MOSS session settings rejected: {error}"));
                }
                if let Some(s) = &mut self.session {
                    s.configured = true;
                }
                self.ready();
            }
            Event::Heard(text) => {
                self.governor.activity(now);
                let spoken = text.trim().trim_end_matches(['。', '.', '！', '!', '，', ',']).to_string();
                self.set(|s| s.heard = text);
                // 固定格式的单步指令本地直接执行，不等模型
                if !self.handled && !self.governor.task && self.config.flag("instant") && nimbus_core::text::instant(&spoken).is_some() {
                    self.handled = true;
                    (self.host)(HostCall::Run(spoken));
                }
            }
            Event::Said(text) => {
                self.governor.activity(now);
                if !self.muted {
                    self.set(|s| s.said = text);
                }
            }
            Event::ReplyStarted { run_id, client_event_id } => {
                if client_event_id.starts_with("verify-") {
                    self.silent_runs.insert(run_id);
                }
            }
            Event::Audio { run_id } => self.muted = self.silent_runs.contains(&run_id),
            Event::ReplyEnded { run_id } => {
                self.silent_runs.remove(&run_id);
                self.muted = false;
                self.governor.activity(now);
            }
            Event::AudioStop => {
                if let Some(sp) = &mut self.speaker {
                    sp.stop();
                }
            }
            Event::Tool { call_id, name, arguments } => self.tool(call_id, &name, arguments),
            Event::Closed { voice_ms, video_ms, standby_voice_ms, standby_video_ms } => {
                let amount = moss::credits(voice_ms, video_ms, standby_voice_ms, standby_video_ms);
                self.session = None;
                let total = add_credits(amount);
                self.set(|s| s.today_credits = total);
                self.governor.closed();
            }
            Event::Error(e) => self.fail(&format!("MOSS: {e}")),
            Event::Other => {}
        }
    }

    fn ready(&mut self) {
        if self.session.as_ref().is_some_and(|s| s.configured && s.negotiated) {
            self.governor.attached(true);
        }
    }

    fn tool(&mut self, call_id: String, name: &str, arguments: Value) {
        if !self.calls.insert(call_id.clone()) {
            return;
        }
        let output = match name {
            "report_screen" => {
                if let Some((tx, since, _)) = self.verify.take() {
                    let _ = tx.send(Answer { calls: vec![(call_id.clone(), name.into(), arguments)], latency: since.elapsed().as_millis() as u64, ..Default::default() });
                }
                self.text(&moss::tool_output(&call_id, "noted"));
                return;
            }
            "run_task" => {
                let task = arguments["task"].as_str().unwrap_or("").trim();
                if self.handled {
                    "Already started from this request; do not call again.".to_string()
                } else if task.is_empty() {
                    "Failed: empty task".into()
                } else {
                    self.handled = true;
                    (self.host)(HostCall::Run(task.to_string()))
                }
            }
            "stop_task" => (self.host)(HostCall::Stop),
            _ => "Unknown tool".into(),
        };
        self.text(&moss::tool_output(&call_id, &output));
        self.text(&moss::continue_after(&call_id));
    }

    fn ask(&mut self, cmd: Cmd) {
        let Cmd::Request(request, reply) = cmd else { return };
        let live = self.governor.video && self.session.as_ref().is_some_and(|s| s.configured);
        match request {
            Request::Ask { instructions, .. } if live => {
                if let Some((old, _, _)) = self.verify.take() {
                    let _ = old.send(Answer::failed("superseded", 0));
                }
                self.verify_id += 1;
                let id = format!("verify-{}", self.verify_id);
                self.text(&moss::instruct(&id, &instructions));
                self.verify = Some((reply, Instant::now(), id));
            }
            _ => {
                let _ = reply.send(Answer::failed("MOSS live view is not active", 0));
            }
        }
    }

    fn microphone(&mut self) {
        if let Some(mic) = &mut self.mic {
            mic.read(&mut self.audio);
        }
        if self.mic_off_at.is_some_and(|t| Instant::now() >= t) {
            (self.mic, self.mic_off_at) = (None, None);
        }
        // 连接期间最多缓存 30 秒
        let excess = self.audio.len().saturating_sub(16_000 * 30);
        self.audio.drain(..excess);
        if !self.governor.open && self.mic.is_none() {
            self.audio.clear();
        }
    }

    /// 按实时速度持续上行；不说话时发静音（模型靠它判断一句话结束）。积压时最多 2 倍速追赶。
    fn uplink_audio(&mut self) {
        let Some(s) = &mut self.session else { return };
        let Some(start) = s.attached_at.filter(|_| s.configured) else { return };
        let due = start.elapsed().as_millis() as u64 * moss::SAMPLES_PER_MS;
        let chunk = (moss::AUDIO_CHUNK_MS * moss::SAMPLES_PER_MS) as usize;
        let backlog = self.audio.len() >= chunk * 2;
        if s.samples + chunk as u64 > due && !(backlog && s.samples < due * 2) {
            return;
        }
        // 说话中但本块还没录满：稍等
        if self.mic.is_some() && self.audio.len() < chunk && due.saturating_sub(s.samples) < chunk as u64 * 4 {
            return;
        }
        let take = self.audio.len().min(chunk);
        let mut pcm: Vec<i16> = self.audio.drain(..take).collect();
        pcm.resize(chunk, 0);
        s.samples += chunk as u64;
        if let Err(e) = s.sock.send_binary(&moss::audio_packet(&pcm)) {
            self.lost(&e);
        }
    }

    /// DXGI 有新画面才编码（最高 10 帧/秒）；静止时每秒一帧。
    fn uplink_video(&mut self) {
        if !self.governor.video || Instant::now() < self.next_frame {
            return;
        }
        let Some(s) = &mut self.session else { return };
        let Some(encoder) = &mut s.encoder else { return };
        self.next_frame = Instant::now() + Duration::from_millis(1000 / s.fps.max(1) as u64);
        let generation = crate::capture::poll();
        if !self.force_key && generation.is_some() && generation == self.last_generation && self.last_frame.elapsed() < Duration::from_secs(1) {
            return;
        }
        let Ok(raw) = crate::vision::recent(Duration::from_millis(60)) else { return };
        let packets = match encoder.encode(&raw.bgra, raw.w, raw.h, self.force_key) {
            Ok(Some((data, key))) => moss::video_packets(s.samples, &data, key),
            Ok(None) => return,
            Err(e) => return self.fail(&e),
        };
        for packet in packets {
            if let Err(e) = s.sock.send_binary(&packet) {
                return self.lost(&e);
            }
        }
        (self.force_key, self.last_generation, self.last_frame) = (false, generation, Instant::now());
        self.set(|s| s.frames += 1);
    }

    fn book(&mut self) {
        let now = self.now();
        if let Some(mut s) = self.session.take() {
            s.meter.stop(now);
            let total = add_credits(s.meter.credits(now));
            self.set(|st| st.today_credits = total);
        }
    }

    fn lost(&mut self, error: &str) {
        self.fail(error);
        self.book();
        self.governor.closed();
        self.governor.talking = false;
        (self.mic, self.connecting) = (None, None);
        self.audio.clear();
        if let Some((tx, _, _)) = self.verify.take() {
            let _ = tx.send(Answer::failed(error, 0));
        }
    }

    /// 发 session.close 并等官方回执（最多 2 秒），以回执记账。
    fn disconnect(&mut self) {
        (self.connecting, self.mic) = (None, None);
        self.audio.clear();
        self.calls.clear();
        self.silent_runs.clear();
        let Some(s) = &self.session else { return };
        if s.sock.send(&moss::close()).is_ok() {
            let end = Instant::now() + Duration::from_secs(2);
            while Instant::now() < end && self.session.is_some() {
                let Some(s) = &self.session else { break };
                match s.sock.recv_raw(Duration::from_millis(100)) {
                    Ok(Some((false, data))) => {
                        if let closed @ Event::Closed { .. } = moss::parse(&String::from_utf8_lossy(&data)) {
                            self.event(closed);
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
        // 没收到回执时按本地估算记账
        self.book();
        self.governor.closed();
    }
}
