//! MOSS-VL-Realtime 会话线程：一条 WebSocket，桌面画面持续推流，提问与回答走同一会话。
//! 协议与调度在 `nimbus_core::vl`（浏览器模拟器编译的是同一份），这里只接网络、抓屏与线程。
//! 两个线程：会话线程只做协议收发（网络消息与编码结果进同一个队列，到达即处理）；
//! 编码线程按节拍抓屏、缩放、编 JPEG，画面没变时直接复用上一张。
use crate::config::Config;
use crate::net::Socket;
use crate::{vision, win};
use nimbus_core::vl::{self, Driver, Ev, Out};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

pub struct Ask {
    /// 新会话用的完整提示
    pub full: String,
    /// 同一会话里只发新增部分
    pub next: String,
    /// 会话身份；None = 旁路小问题，不改变当前会话归属
    pub key: Option<u64>,
    /// 指定画面（放大图 / 复核裁剪图）：本轮暂停桌面推流
    pub still: Option<Vec<u8>>,
    pub events: Sender<Ev>,
}

enum Cmd {
    Ask(Box<Config>, Ask),
    Finish,
    Warm(Box<Config>),
    Shutdown,
    /// (会话编号, 服务端消息)；旧会话迟到的消息按编号丢弃
    Net(u64, Result<String, String>),
    Shot(Shot),
}

/// 请编码线程在 `not_before` 时刻抓一帧。
#[derive(Clone, Copy)]
struct Job {
    not_before: Instant,
    width: i32,
}

struct Shot {
    taken: Instant,
    /// 内容编号：画面（含光标）没变则编号不变
    id: u64,
    encode_ms: u64,
    jpeg: Result<Arc<Vec<u8>>, String>,
}

#[derive(Default, Clone)]
pub struct Status {
    pub state: &'static str,
    pub frames: u64,
    pub session_secs: u64,
    pub context_tokens: u64,
    pub ttft_ms: u64,
    /// 最近 2 秒内服务端实际接收的帧率
    pub fps: f64,
    /// 帧头到 ready 的往返时间
    pub rtt_ms: u64,
    pub encode_ms: u64,
    pub error: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status { state: "off", ..Default::default() }));
/// 确认卡片打开时停止推送画面
static PAUSED: AtomicBool = AtomicBool::new(false);
static WORKER: LazyLock<Sender<Cmd>> = LazyLock::new(|| {
    let (tx, rx) = channel();
    let (jobs, queue) = channel();
    let results = tx.clone();
    std::thread::spawn(move || encoder(queue, results));
    let inbox = tx.clone();
    std::thread::spawn(move || Worker::new(inbox, jobs).run(rx));
    tx
});

fn encoder(jobs: Receiver<Job>, results: Sender<Cmd>) {
    // 上一张：(原始帧, 光标, 宽度, JPEG)。原始帧只在 GDI 下保留（逐字节比较）；DXGI 有呈现代号，
    // 不持有整屏缓冲，抓屏模块才能原地复用
    let mut last: Option<(Option<Arc<win::Frame>>, nimbus_core::geom::Point, i32, Arc<Vec<u8>>)> = None;
    let mut id = 0u64;
    let mut generation = None;
    while let Ok(mut job) = jobs.recv() {
        // 等到节拍点再抓，画面最新；期间来了更急的任务就换成它
        loop {
            match jobs.recv_timeout(job.not_before.saturating_duration_since(Instant::now())) {
                Ok(newer) => job = newer,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        let taken = Instant::now();
        // DXGI 呈现代号没变 = 屏幕没有任何变化，连整屏复制都省掉
        let now_generation = crate::capture::poll();
        let cursor = win::cursor();
        let unchanged = last.as_ref().is_some_and(|l| now_generation.is_some() && now_generation == generation && l.1 == cursor && l.2 == job.width);
        let jpeg = if unchanged {
            Ok(last.as_ref().expect("checked above").3.clone())
        } else {
            vision::recent(Duration::from_millis(15)).and_then(|f| {
                if let Some(l) = &last
                    && now_generation.is_none()
                    && l.1 == cursor
                    && l.2 == job.width
                    && l.0.as_ref().is_some_and(|old| old.bgra == f.bgra)
                {
                    return Ok(l.3.clone());
                }
                let jpeg = Arc::new(vision::stream_jpeg(&f, job.width)?);
                id += 1;
                last = Some((now_generation.is_none().then_some(f), cursor, job.width, jpeg.clone()));
                Ok(jpeg)
            })
        };
        generation = now_generation;
        let shot = Shot { taken, id, encode_ms: taken.elapsed().as_millis() as u64, jpeg };
        if results.send(Cmd::Shot(shot)).is_err() {
            return;
        }
    }
}

pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_status(f: impl FnOnce(&mut Status)) {
    f(&mut STATUS.lock().unwrap_or_else(|e| e.into_inner()));
}

pub fn ask(c: &Config, ask: Ask) {
    let _ = WORKER.send(Cmd::Ask(Box::new(c.clone()), ask));
}

/// 本轮结束：之后的增量丢弃。
pub fn finish() {
    let _ = WORKER.send(Cmd::Finish);
}

/// 提前建好会话（用户开始打字时），任务下达后不再等握手。
pub fn warm(c: &Config) {
    if !c.api_key.is_empty() {
        let _ = WORKER.send(Cmd::Warm(Box::new(c.clone())));
    }
}

pub fn pause(on: bool) {
    PAUSED.store(on, Ordering::SeqCst);
}

/// 挂断（停止计费）。
pub fn shutdown() {
    let _ = WORKER.send(Cmd::Shutdown);
}

struct Session {
    sock: Socket,
    driver: Driver,
    opened: Instant,
    conversation: u64,
    id: u64,
    /// 帧头发出时刻（量往返）
    header_at: Option<Instant>,
    /// 最近 2 秒内被接收帧的时刻
    accepted: VecDeque<Instant>,
    counted: u64,
    rtt_ms: u64,
}

struct Worker {
    session: Option<Session>,
    sessions: u64,
    inbox: Sender<Cmd>,
    jobs: Sender<Job>,
    /// 编码线程手上任务的计划时刻
    requested: Option<Instant>,
    shot: Option<Shot>,
    sent_id: u64,
    /// 抓屏失败（锁屏、UAC 安全桌面）后，这之前不再重试，避免空转
    retry_after: Option<Instant>,
    config: Config,
    events: Option<Sender<Ev>>,
    still: Option<Arc<Vec<u8>>>,
    asked: Option<Instant>,
    /// 提问时刻：早于它抓的画面不能当作提问依据
    question: Instant,
    used: Option<Instant>,
}

impl Worker {
    fn new(inbox: Sender<Cmd>, jobs: Sender<Job>) -> Self {
        Worker { session: None, sessions: 0, inbox, jobs, requested: None, shot: None, sent_id: 0, retry_after: None, config: Config::default(), events: None, still: None, asked: None, question: Instant::now(), used: None }
    }

    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            // 有会话时最多睡到下一个节拍点（消息到达会立即唤醒）；空闲时阻塞等命令
            let cmd = match &self.session {
                Some(s) => {
                    let due = s.driver.due_in(s.opened.elapsed().as_millis() as u64);
                    rx.recv_timeout(Duration::from_millis(if due == 0 { 10 } else { due.min(10) })).ok()
                }
                None => rx.recv().ok(),
            };
            match cmd {
                Some(Cmd::Ask(c, ask)) => self.ask(*c, ask),
                Some(Cmd::Warm(c)) => {
                    self.config = *c;
                    self.used = Some(Instant::now());
                    if self.session.is_none() && let Err(e) = self.open() {
                        set_status(|s| s.error = e);
                    }
                }
                Some(Cmd::Finish) => {
                    self.events = None;
                    self.still = None;
                    self.used = Some(Instant::now());
                    if let Some(s) = &mut self.session {
                        s.driver.finish();
                    }
                }
                Some(Cmd::Shutdown) => self.close(None),
                Some(Cmd::Net(id, message)) => self.receive(id, message),
                Some(Cmd::Shot(shot)) => {
                    self.requested = None;
                    set_status(|s| s.encode_ms = shot.encode_ms);
                    self.shot = Some(shot);
                }
                None => {}
            }
            self.stream();
            self.idle();
        }
    }

    fn open(&mut self) -> Result<(), String> {
        set_status(|s| (s.state, s.error) = ("connecting", String::new()));
        let url = vl::url(&self.config.string("mossUrl", ""));
        let mut last = "Enter your MOSS API Key in Settings".to_string();
        // 备用 Key：限流或鉴权失败时换下一把
        for key in self.config.api_keys() {
            self.sessions += 1;
            let (id, inbox) = (self.sessions, self.inbox.clone());
            match Socket::connect(&url, &key, move |m| inbox.send(Cmd::Net(id, m)).is_ok()) {
                Ok(sock) => {
                    let max = self.config.int("maxNewTokens", 768).clamp(64, 4096) as u32;
                    self.session = Some(Session { sock, driver: Driver::new(max), opened: Instant::now(), conversation: 0, id, header_at: None, accepted: VecDeque::new(), counted: 0, rtt_ms: 0 });
                    (self.shot, self.sent_id) = (None, 0);
                    return Ok(());
                }
                Err(e) => last = e,
            }
        }
        set_status(|s| s.state = "off");
        Err(format!("MOSS connection failed: {last}"))
    }

    fn close(&mut self, why: Option<String>) {
        if let Some(s) = self.session.take() {
            let _ = s.sock.send(&vl::abort());
        }
        self.shot = None;
        if let Some(why) = why {
            if let Some(tx) = self.events.take() {
                let _ = tx.send(Ev::Closed(why.clone()));
            }
            set_status(|s| s.error = why);
        }
        set_status(|s| (s.state, s.session_secs, s.fps) = ("off", 0, 0.0));
    }

    fn ask(&mut self, c: Config, ask: Ask) {
        self.config = c;
        // 换任务或上下文快满时换新会话，旧画面历史不带过去
        if let Some(s) = &self.session {
            let other = ask.key.is_some_and(|k| s.conversation != 0 && s.conversation != k);
            // 旁路小问题不触发轮换；主对话超过 10 分钟也换新，限制服务端画面缓存
            let stale = ask.key.is_some() && s.opened.elapsed() > Duration::from_secs(600);
            if other || stale || s.driver.context_tokens > vl::ROTATE_TOKENS || s.driver.closed {
                self.close(None);
            }
        }
        self.events = Some(ask.events.clone());
        if self.session.is_none() && let Err(e) = self.open() {
            return self.close(Some(e));
        }
        let Some(s) = &mut self.session else { return };
        let prompt = match ask.key {
            Some(k) if s.conversation == k => ask.next,
            Some(k) => {
                s.conversation = k;
                ask.full
            }
            None => ask.full,
        };
        s.driver.ask(prompt);
        self.still = ask.still.map(Arc::new);
        (self.asked, self.used, self.question) = (Some(Instant::now()), Some(Instant::now()), Instant::now());
    }

    fn receive(&mut self, id: u64, message: Result<String, String>) {
        let Some(s) = &mut self.session else { return };
        if s.id != id {
            return;
        }
        let text = match message {
            Ok(t) => t,
            Err(e) => return self.close(Some(e)),
        };
        let mut failure = None;
        let (out, events) = s.driver.on_message(&text);
        for o in out {
            let sent = match o {
                Out::Text(t) => s.sock.send(&t),
                Out::Binary(b) => {
                    // 服务端 ready 之后才发二进制：此刻量到的就是一次往返
                    if let Some(at) = s.header_at.take() {
                        s.rtt_ms = at.elapsed().as_millis() as u64;
                    }
                    s.sock.send_binary(&b)
                }
            };
            if let Err(e) = sent {
                failure = Some(e);
            }
        }
        if s.driver.frames > s.counted {
            s.counted = s.driver.frames;
            s.accepted.push_back(Instant::now());
        }
        for e in events {
            match e {
                Ev::Ready => set_status(|st| st.state = "live"),
                Ev::Delta(d) => {
                    if let Some(at) = self.asked.take() {
                        set_status(|st| st.ttft_ms = at.elapsed().as_millis() as u64);
                    }
                    if let Some(tx) = &self.events {
                        let _ = tx.send(Ev::Delta(d));
                    }
                }
                Ev::Closed(why) => failure = Some(why),
                other => {
                    if let Some(tx) = &self.events {
                        let _ = tx.send(other);
                    }
                }
            }
        }
        if let Some(e) = failure {
            self.close(Some(e));
        }
    }

    fn stream(&mut self) {
        let fps = self.config.int("streamFps", 10).clamp(1, 10) as u32;
        let width = self.config.int("frameWidth", 1280).clamp(640, 2560) as i32;
        // 恒速：画面没变也按节拍送（复用同一张 JPEG，几乎不占 CPU），模型的时间轴均匀
        let steady = self.config.values.get("steadyStream").and_then(serde_json::Value::as_bool).unwrap_or(true);
        let Some(s) = &mut self.session else { return };
        let now = s.opened.elapsed().as_millis() as u64;
        while s.accepted.front().is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
            s.accepted.pop_front();
        }
        set_status(|st| {
            st.session_secs = now / 1000;
            st.frames = s.driver.frames;
            st.context_tokens = s.driver.context_tokens;
            st.fps = match (s.accepted.front(), s.accepted.back()) {
                (Some(first), Some(last)) if last > first => (s.accepted.len() - 1) as f64 / last.duration_since(*first).as_secs_f64(),
                _ => 0.0,
            };
            st.rtt_ms = s.rtt_ms;
        });
        if !s.driver.ready || (PAUSED.load(Ordering::SeqCst) && !s.driver.busy()) {
            return;
        }
        let sent = if let Some(still) = &self.still {
            // 指定画面（放大图 / 复核裁剪图）：不抓桌面
            if !s.driver.wants_frame(now, false, fps) {
                return;
            }
            Some(s.driver.frame(now, still.to_vec()))
        } else {
            let urgent = s.driver.urgent();
            // 过期的预抓帧丢掉：提问之前抓的，或放得比一个节拍（高延迟时一次往返）还久
            let max_age = Duration::from_millis((1000 / fps as u64).max(s.rtt_ms) + 10);
            if self.shot.as_ref().is_some_and(|f| (urgent && f.taken < self.question) || f.taken.elapsed() > max_age) {
                self.shot = None;
            }
            match &self.shot {
                Some(shot) if s.driver.wants_frame(now, steady || shot.id != self.sent_id, fps) => {
                    let shot = self.shot.take().expect("matched above");
                    match shot.jpeg {
                        Ok(jpeg) => {
                            self.sent_id = shot.id;
                            if self.retry_after.take().is_some() {
                                set_status(|st| st.error.clear());
                            }
                            Some(s.driver.frame(now, jpeg.to_vec()))
                        }
                        Err(e) => {
                            self.retry_after = Some(Instant::now() + Duration::from_millis(200));
                            set_status(|st| st.error = e);
                            None
                        }
                    }
                }
                Some(_) => None,
                None => {
                    // 帧还在途中时就开始抓下一帧，编码与网络往返重叠
                    if !s.driver.awaiting_ready() {
                        let encode = status().encode_ms;
                        let wait = Duration::from_millis(s.driver.due_in(now).saturating_sub(encode));
                        let at = self.retry_after.map_or(Instant::now() + wait, |r| r.max(Instant::now() + wait));
                        if self.requested.is_none_or(|r| urgent && r > at) && self.jobs.send(Job { not_before: at, width }).is_ok() {
                            self.requested = Some(at);
                        }
                    }
                    None
                }
            }
        };
        for o in sent.into_iter().flatten() {
            if let Out::Text(t) = o {
                s.header_at = Some(Instant::now());
                if let Err(e) = s.sock.send(&t) {
                    return self.close(Some(e));
                }
            }
        }
    }

    /// 按时长计费：闲置超过设定秒数就挂断（0 = 常驻观察）。
    fn idle(&mut self) {
        let limit = self.config.int("idleSec", 60);
        if self.session.as_ref().is_some_and(|s| !s.driver.busy()) && limit > 0 && self.used.is_some_and(|t| t.elapsed() > Duration::from_secs(limit as u64)) {
            self.close(None);
        }
    }
}
