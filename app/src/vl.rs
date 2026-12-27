//! MOSS-VL-Realtime 会话线程：一条 WebSocket，桌面画面持续推流，提问与回答走同一会话。
//! 协议与调度在 `nimbus_core::vl`（浏览器模拟器编译的是同一份），这里只接网络、抓屏与线程。
use crate::config::Config;
use crate::net::Socket;
use crate::vision;
use nimbus_core::image::change_ratio;
use nimbus_core::vl::{self, Driver, Ev, Out};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{LazyLock, Mutex};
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
}

#[derive(Default, Clone)]
pub struct Status {
    pub state: &'static str,
    pub frames: u64,
    pub session_secs: u64,
    pub context_tokens: u64,
    pub ttft_ms: u64,
    pub error: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status { state: "off", ..Default::default() }));
/// 确认卡片打开时停止推送画面
static PAUSED: AtomicBool = AtomicBool::new(false);
static WORKER: LazyLock<Sender<Cmd>> = LazyLock::new(|| {
    let (tx, rx) = channel();
    std::thread::spawn(move || Worker::default().run(rx));
    tx
});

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
}

#[derive(Default)]
struct Worker {
    session: Option<Session>,
    config: Config,
    events: Option<Sender<Ev>>,
    still: Option<Vec<u8>>,
    asked: Option<Instant>,
    used: Option<Instant>,
    generation: Option<u64>,
    thumb: Vec<u8>,
    dirty: bool,
    polled: Option<Instant>,
}

impl Worker {
    fn run(mut self, rx: Receiver<Cmd>) {
        loop {
            // 有会话时 4 ms 一圈；空闲时阻塞等命令
            let cmd = if self.session.is_some() { rx.recv_timeout(Duration::from_millis(4)).ok() } else { rx.recv().ok() };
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
                None => {}
            }
            self.receive();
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
            match Socket::connect(&url, &key) {
                Ok(sock) => {
                    let max = self.config.int("maxNewTokens", 768).clamp(64, 4096) as u32;
                    self.session = Some(Session { sock, driver: Driver::new(max), opened: Instant::now(), conversation: 0 });
                    (self.generation, self.dirty) = (None, true);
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
        if let Some(why) = why {
            if let Some(tx) = self.events.take() {
                let _ = tx.send(Ev::Closed(why.clone()));
            }
            set_status(|s| s.error = why);
        }
        set_status(|s| (s.state, s.session_secs) = ("off", 0));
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
        self.still = ask.still;
        self.asked = Some(Instant::now());
        self.used = Some(Instant::now());
        self.dirty = true;
    }

    fn receive(&mut self) {
        let mut failure = None;
        while let Some(s) = &mut self.session {
            let text = match s.sock.recv(Duration::ZERO) {
                Ok(Some(t)) => t,
                Ok(None) => break,
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            };
            let (out, events) = s.driver.on_message(&text);
            for o in out {
                let sent = match o {
                    Out::Text(t) => s.sock.send(&t),
                    Out::Binary(b) => s.sock.send_binary(&b),
                };
                if let Err(e) = sent {
                    failure = Some(e);
                }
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
            if failure.is_some() {
                break;
            }
        }
        if let Some(e) = failure {
            self.close(Some(e));
        }
    }

    /// DXGI 呈现代号变了就是有变化；GDI 时每 100 ms 比较缩略图。
    fn changed(&mut self) {
        match crate::capture::poll() {
            Some(g) => {
                if self.generation != Some(g) {
                    (self.generation, self.dirty) = (Some(g), true);
                }
            }
            None => {
                if self.polled.is_none_or(|t| t.elapsed() >= Duration::from_millis(100)) {
                    self.polled = Some(Instant::now());
                    if let Ok(f) = vision::recent(Duration::from_millis(90)) {
                        let small = vision::scaled(&f, 480);
                        if self.thumb.len() != small.bgra.len() || change_ratio(&self.thumb, &small.bgra, 24) > 0.0001 {
                            self.dirty = true;
                            self.thumb = small.bgra.to_vec();
                        }
                    }
                }
            }
        }
    }

    fn stream(&mut self) {
        if self.session.is_none() {
            return;
        }
        if self.still.is_none() {
            self.changed();
        }
        let fps = self.config.int("streamFps", 4).clamp(1, 10) as u32;
        let width = self.config.int("frameWidth", 1280).clamp(640, 2560) as i32;
        let Some(s) = &mut self.session else { return };
        let now = s.opened.elapsed().as_millis() as u64;
        set_status(|st| {
            st.session_secs = now / 1000;
            st.frames = s.driver.frames;
            st.context_tokens = s.driver.context_tokens;
        });
        if (PAUSED.load(Ordering::SeqCst) && !s.driver.busy()) || !s.driver.wants_frame(now, self.dirty, fps) {
            return;
        }
        let jpeg = match &self.still {
            Some(j) => Ok(j.clone()),
            // 抓“此刻”的画面：不排队、不重发旧帧
            None => vision::recent(Duration::from_millis(15)).and_then(|f| vision::stream_jpeg(&f, width)),
        };
        let Ok(jpeg) = jpeg else { return };
        self.dirty = false;
        for o in s.driver.frame(now, jpeg) {
            if let Out::Text(t) = o && let Err(e) = s.sock.send(&t) {
                return self.close(Some(e));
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
