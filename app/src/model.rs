//! DeepSeek 调用层：官方接口 HTTPS(HTTP/2) + SSE 流。读线程收字节，主线程解析并在动作 JSON 闭合的瞬间执行。
//! `Live::turn`（主循环一步）与 `complete`（复核、子任务的旁路提问）。协议在 `nimbus_core::deepseek`。
use crate::config::Config;
use crate::net::{self, Handle};
use crate::win::R;
use nimbus_core::deepseek::{self, Decoder, Ev, MAX_CALLS, Options, Sse, Think, Usage};
pub use nimbus_core::deepseek::{Reply, Sink};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Status {
    pub state: &'static str,
    pub requests: u64,
    pub ttft_ms: u64,
    pub elapsed_ms: u64,
    pub upload_kb: u64,
    /// 本次程序运行累计用量
    pub usage: Usage,
    pub error: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status { state: "off", ..Default::default() }));
static SERIAL: AtomicU64 = AtomicU64::new(1);
static WARMING: AtomicBool = AtomicBool::new(false);
static WARMED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_status(f: impl FnOnce(&mut Status)) {
    f(&mut STATUS.lock().unwrap_or_else(|e| e.into_inner()));
}

/// 候选地址：默认官方接口；设置里填了（网关、本地测试）就用它。
pub fn endpoints(c: &Config) -> Vec<String> {
    vec![deepseek::url(&c.string("apiUrl", ""))]
}

fn auth(key: &str) -> String {
    format!("Authorization: Bearer {key}\r\n")
}

/// 选线路并返回最快的地址。
fn route(c: &Config, key: &str) -> String {
    let urls = endpoints(c);
    let probes: Vec<String> = urls.iter().map(|u| deepseek::probe_url(u)).collect();
    let i = net::choose(&probes, &auth(key), &c.string("route", "auto"));
    urls[i].clone()
}

/// 用户开始打字时就完成 DNS / TCP / TLS 握手，任务的第一个请求直接走热连接。不消耗 Token。
pub fn preconnect(c: &Config) {
    let Some(key) = c.api_keys().into_iter().next() else { return };
    let fresh = WARMED.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < Duration::from_secs(20));
    if fresh || WARMING.swap(true, Ordering::SeqCst) {
        return;
    }
    let c = c.clone();
    std::thread::spawn(move || {
        let url = route(&c, &key);
        match net::request("GET", &deepseek::probe_url(&url), &auth(&key), &[], 8_000, Default::default()).and_then(|r| r.body(1 << 16).map(|_| r.status)) {
            Ok(401 | 403) => set_status(|s| s.error = explain(401, "")),
            Ok(_) => *WARMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now()),
            Err(e) => set_status(|s| s.error = e),
        }
        WARMING.store(false, Ordering::SeqCst);
    });
}

fn explain(status: u32, body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let detail = v["error"]["message"].as_str().or_else(|| v["message"].as_str()).unwrap_or("");
    let hint = match status {
        400 => "DeepSeek rejected the request",
        401 => "DeepSeek API Key rejected: create one at platform.deepseek.com/api_keys and paste it in Settings",
        402 => "DeepSeek balance exhausted: top up at platform.deepseek.com, then retry",
        403 => "Access denied by DeepSeek",
        404 => "Model or endpoint not found (leave the endpoint blank to use api.deepseek.com)",
        422 => "DeepSeek rejected a request parameter",
        429 => "Rate limited by DeepSeek",
        500 | 502 | 503 => "DeepSeek is busy",
        _ => "DeepSeek request failed",
    };
    format!("{hint} (HTTP {status}) {}", nimbus_core::text::cut(detail, 200)).trim().into()
}

enum Msg {
    Data(Vec<u8>),
    End,
    Http(u32, String),
    Net(String),
}

enum Fail {
    /// 换一把 Key 可能解决
    Key(String),
    Other(String),
}

/// 一次任务（或一次旁路提问）的会话。连接由 WinHTTP 连接池复用。
#[derive(Default)]
pub struct Live;

impl Live {
    /// 一轮决策。动作一解析出来就交给 `sink` 执行。
    pub fn turn(&mut self, c: &Config, messages: &[Value], think: Think, sink: &mut dyn Sink) -> R<Reply> {
        let keys = c.api_keys();
        if keys.is_empty() {
            return Err("Enter your DeepSeek API Key in Settings".into());
        }
        let options = Options { think, max_tokens: c.int("maxTokens", 1024).clamp(256, 16384) };
        let body = Arc::new(deepseek::request(messages, options).to_string().into_bytes());
        set_status(|s| {
            (s.state, s.error, s.upload_kb) = ("requesting", String::new(), body.len() as u64 / 1024);
            s.requests += 1;
        });
        let (mut index, mut retried) = (0, false);
        loop {
            let url = route(c, &keys[index]);
            let mut reply = Reply::default();
            let outcome = self.attempt(c, &url, &keys[index], body.clone(), think, sink, &mut reply);
            set_status(|s| s.usage.add(reply.usage));
            let error = match outcome {
                Ok(()) => {
                    set_status(|s| (s.state, s.elapsed_ms) = ("ready", reply.elapsed));
                    return Ok(reply);
                }
                // 已经收到内容后绝不重发（动作可能已执行）
                Err(_) if !reply.calls.is_empty() => return Ok(reply),
                Err(Fail::Key(e)) if index + 1 < keys.len() => {
                    index += 1;
                    set_status(|s| s.error = e);
                    continue;
                }
                Err(Fail::Key(e) | Fail::Other(e)) => e,
            };
            if !retried && reply.content.is_empty() && !sink.stop() && (error.contains("Network") || error.contains("Stream") || error.contains("429") || error.contains("HTTP 5")) {
                retried = true;
                std::thread::sleep(Duration::from_millis(if error.contains("429") { 800 } else { 50 }));
                continue;
            }
            set_status(|s| (s.state, s.error) = ("off", error.clone()));
            return Err(error);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn attempt(&mut self, c: &Config, url: &str, key: &str, body: Arc<Vec<u8>>, think: Think, sink: &mut dyn Sink, reply: &mut Reply) -> Result<(), Fail> {
        // 超级深度思考允许更长的静默与总时长
        let base = c.int("turnTimeoutSec", 45).clamp(10, 180) as u64;
        let timeout = Duration::from_secs(if think == Think::Max { base.max(120) } else { base });
        let headers = format!("{}Content-Type: application/json\r\nAccept: text/event-stream\r\n", auth(key));
        let slot: Arc<Handle> = Default::default();
        let (tx, rx) = channel();
        let (url, cancel, timeout_ms) = (url.to_string(), slot.clone(), timeout.as_millis() as i32);
        let clock = Instant::now();
        std::thread::spawn(move || {
            let response = match net::request("POST", &url, &headers, &body, timeout_ms, slot) {
                Ok(r) => r,
                Err(e) => return drop(tx.send(Msg::Net(e))),
            };
            if response.status != 200 {
                let text = response.body(1 << 16).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                return drop(tx.send(Msg::Http(response.status, text)));
            }
            let mut buf = vec![0u8; 16384];
            loop {
                let msg = match response.read_available(&mut buf) {
                    Ok(0) => Msg::End,
                    Ok(n) => Msg::Data(buf[..n].to_vec()),
                    Err(e) => Msg::Net(e),
                };
                let last = !matches!(msg, Msg::Data(_));
                if tx.send(msg).is_err() || last {
                    return;
                }
            }
        });

        let (mut sse, mut decoder) = (Sse::default(), Decoder::default());
        let serial = SERIAL.fetch_add(1, Ordering::SeqCst);
        let mut last = Instant::now();
        let dispatch = |events: Vec<Ev>, reply: &mut Reply, sink: &mut dyn Sink| -> Result<(), Fail> {
            for ev in events {
                if reply.ttft == 0 {
                    reply.ttft = clock.elapsed().as_millis().max(1) as u64;
                    set_status(|s| (s.state, s.ttft_ms) = ("streaming", reply.ttft));
                }
                match ev {
                    Ev::Text(t) => {
                        reply.content.push_str(&t);
                        sink.delta("text", &t);
                    }
                    Ev::Reasoning(t) => {
                        reply.reasoning_chars += t.chars().count();
                        sink.delta("thinking", &t);
                    }
                    Ev::Call(name, args) => {
                        if reply.calls.len() < MAX_CALLS && !reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
                            if reply.first_action == 0 {
                                reply.first_action = clock.elapsed().as_millis().max(1) as u64;
                            }
                            let call = deepseek::call(&format!("c{serial}_{}", reply.calls.len()), &name, &args);
                            reply.calls.push(call.clone());
                            sink.tool(&call);
                        }
                    }
                    Ev::Error(e) => return Err(Fail::Other(format!("DeepSeek error: {e}"))),
                }
            }
            Ok(())
        };
        let result = loop {
            if sink.stop() {
                reply.finish = "interrupted".into();
                cancel.close();
                break Ok(());
            }
            match rx.recv_timeout(Duration::from_millis(5)) {
                Ok(Msg::Data(bytes)) => {
                    let events: Vec<Ev> = sse.feed(&bytes).iter().flat_map(|v| decoder.chunk(v)).collect();
                    if let Err(e) = dispatch(events, reply, sink) {
                        break Err(e);
                    }
                    if sse.done {
                        break Ok(());
                    }
                    // 动作在回调里执行：执行耗时不算模型沉默
                    last = Instant::now();
                }
                Ok(Msg::End) => break if decoder.content.is_empty() && reply.calls.is_empty() && decoder.finish.is_empty() { Err(Fail::Other("Stream ended without any output".into())) } else { Ok(()) },
                Ok(Msg::Http(status, text)) => {
                    let e = explain(status, &text);
                    break Err(if matches!(status, 401 | 402 | 403 | 429) { Fail::Key(e) } else { Fail::Other(e) });
                }
                Ok(Msg::Net(e)) => break Err(Fail::Other(e)),
                Err(RecvTimeoutError::Timeout) => {
                    if last.elapsed() > timeout || clock.elapsed() > timeout * if think == Think::Off { 4 } else { 6 } {
                        cancel.close();
                        break Err(Fail::Other(format!("The model gave no answer within {} s", timeout.as_secs())));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => break Err(Fail::Other("Network error: the stream dropped".into())),
            }
        };
        reply.usage = decoder.usage;
        let result = result.and_then(|()| if reply.finish == "interrupted" { Ok(()) } else { dispatch(decoder.finish(), reply, sink) });
        reply.elapsed = clock.elapsed().as_millis() as u64;
        reply.route = deepseek::MODEL.into();
        if reply.finish.is_empty() {
            reply.finish = if !decoder.finish.is_empty() { decoder.finish.clone() } else if reply.calls.is_empty() { "stop".into() } else { "tool_calls".into() };
        }
        result
    }
}

struct Quiet<'a>(&'a dyn Fn() -> bool);
impl Sink for Quiet<'_> {
    fn delta(&mut self, _: &str, _: &str) {}
    fn tool(&mut self, _: &Value) {}
    fn stop(&self) -> bool {
        (self.0)()
    }
}

/// `nimbus probe`：用正式任务同一条路径验证 Key、模型与动作解析（不截屏、不执行动作）。
pub fn probe(c: &Config) -> R<String> {
    let screen = crate::win::screen();
    let system = nimbus_core::prompt::system(&nimbus_core::prompt::Screen { w: screen.w, h: screen.h, batch: c.flag("batch"), smart_wait: c.flag("smartWait"), subagents: c.flag("subagents"), interval_ms: deepseek::click_interval(c.int("clickIntervalMs", 18)), guide: false }, &[], "");
    let messages = [json!({ "role": "system", "content": system }), json!({ "role": "user", "content": "Connection check, no screen action: call computer_use with action=terminate, status=success and text=ok now." })];
    let clock = Instant::now();
    let halted = || clock.elapsed() > Duration::from_secs(60);
    let reply = Live.turn(c, &messages, Think::Off, &mut Quiet(&halted))?;
    if !reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
        return Err(format!("the model answered but no terminate action was parsed (said: {})", nimbus_core::text::cut(reply.content.trim(), 200)));
    }
    Ok(format!("OK {} ({}) works; first token {} ms, first action {} ms, tokens {}+{}, route {}", deepseek::MODEL, deepseek::MODEL_VERSION, reply.ttft, reply.first_action, reply.usage.input, reply.usage.output, net::route()))
}

/// 单次提问（子任务、点击定位复核、看图回答是否）。
pub fn complete(c: &Config, messages: Vec<Value>, stop: &dyn Fn() -> bool, timeout: Duration) -> R<String> {
    let clock = Instant::now();
    let halted = || stop() || clock.elapsed() > timeout;
    let reply = Live.turn(c, &messages, Think::Off, &mut Quiet(&halted))?;
    if reply.content.trim().is_empty() {
        return Err(if stop() { "stopped by user".into() } else { "timed out".into() });
    }
    Ok(reply.content)
}
