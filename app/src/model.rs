//! Qwen3.8-Flash 调用层：`turn`（带工具，边收边执行）与 `complete`（复核、子任务等旁路小问题）。
//! 协议解析在 `nimbus_core::qwen`（浏览器模拟器编译的是同一份），这里只接网络与线程。
use crate::config::Config;
use crate::net::{self, Handle};
use crate::win::R;
pub use nimbus_core::qwen::{Reply, Sink};
use nimbus_core::qwen::{self, Ev, MAX_CALLS, Options};
use serde_json::{Value, json};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub struct Status {
    pub state: &'static str,
    pub model: String,
    pub requests: u64,
    pub ttft_ms: u64,
    pub elapsed_ms: u64,
    pub upload_kb: u64,
    pub tokens: u64,
    pub cached: u64,
    pub thinking: bool,
    pub error: String,
}

static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status { state: "off", ..Default::default() }));
static WARMED: Mutex<Option<Instant>> = Mutex::new(None);

pub fn status() -> Status {
    STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_status(f: impl FnOnce(&mut Status)) {
    f(&mut STATUS.lock().unwrap_or_else(|e| e.into_inner()));
}

fn model_id(c: &Config) -> String {
    c.string("modelId", qwen::MODEL)
}

/// 接口地址：设置优先（完整 URL 或业务空间 ID），其次环境变量里的业务空间 ID，最后北京站公共域名。
fn endpoint(c: &Config) -> String {
    let saved = c.string("apiUrl", "");
    if !saved.is_empty() {
        return saved;
    }
    std::env::var("DASHSCOPE_WORKSPACE_ID").ok().filter(|w| qwen::is_workspace_id(w.trim())).unwrap_or_default()
}

/// 用户开始打字时就建好 TLS / HTTP2 连接：只查模型列表，不产生费用，不发送屏幕。
pub fn preconnect(c: &Config) {
    let Some(key) = c.api_keys().into_iter().next() else { return };
    {
        let mut at = WARMED.lock().unwrap_or_else(|e| e.into_inner());
        if at.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return;
        }
        *at = Some(Instant::now());
    }
    let url = qwen::models_url(&endpoint(c));
    let mode = c.string("route", "auto");
    std::thread::spawn(move || {
        if let Some(status @ (401 | 403)) = net::warm(&url, &format!("Authorization: Bearer {key}\r\n"), &mode) {
            set_status(|s| s.error = format!("API Key rejected (HTTP {status})"));
        }
    });
}

enum Chunk {
    Data(Vec<u8>),
    Refused(u32, String),
    Failed(String),
    End,
}

/// 读线程独占连接：动作执行期间网络照常接收。关闭 `slot` 即取消。
fn post(url: String, key: String, body: Vec<u8>, timeout: Duration) -> (Receiver<Chunk>, Arc<Handle>) {
    let (tx, rx) = channel();
    let slot: Arc<Handle> = Default::default();
    let cancel = slot.clone();
    std::thread::spawn(move || {
        let headers = format!("Authorization: Bearer {key}\r\nContent-Type: application/json\r\nAccept: text/event-stream\r\n");
        let response = match net::request("POST", &url, &headers, &body, timeout.as_millis() as i32, slot) {
            Ok(r) => r,
            Err(e) => return drop(tx.send(Chunk::Failed(e))),
        };
        if response.status != 200 {
            let text = response.body(4096).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            return drop(tx.send(Chunk::Refused(response.status, text)));
        }
        let mut buf = [0u8; 16384];
        loop {
            match response.read(&mut buf) {
                Ok(0) => break drop(tx.send(Chunk::End)),
                Ok(n) => {
                    if tx.send(Chunk::Data(buf[..n].to_vec())).is_err() {
                        break;
                    }
                }
                Err(e) => break drop(tx.send(Chunk::Failed(e))),
            }
        }
    });
    (rx, cancel)
}

fn explain(status: u32, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body).ok().and_then(|v| v["error"]["message"].as_str().or_else(|| v["message"].as_str()).map(String::from)).unwrap_or_else(|| nimbus_core::text::cut(body.trim(), 200));
    let hint = match status {
        400 if body.contains("Arrearage") => "Alibaba Cloud account is in arrears: top up, then retry",
        401 => "API Key rejected (use a China (Beijing) Model Studio key that matches the endpoint)",
        402 => "Balance exhausted: top up the Alibaba Cloud account",
        403 => "Access denied: activate qwen3.8-flash in Model Studio (Beijing) and check the workspace",
        404 => "Model or endpoint not found (check Model ID and endpoint)",
        429 => "Rate limited",
        _ => "Model request failed",
    };
    format!("{hint} (HTTP {status}) {detail}").trim().to_string()
}

struct Call<'a> {
    messages: &'a [Value],
    tools: &'a [Value],
    effort: Option<&'a str>,
    max_tokens: u32,
}

/// 发一次请求并解析到结束。已经收到内容后绝不重发（动作可能已执行）。
fn stream(c: &Config, call: Call, stop: &dyn Fn() -> bool, limit: Duration, on: &mut dyn FnMut(Ev, &mut Reply)) -> R<Reply> {
    let url = qwen::url(&endpoint(c));
    let thinking = call.effort.is_some();
    let model = model_id(c);
    let options = Options { url: &url, model: &model, effort: call.effort, max_tokens: call.max_tokens, parallel: c.flag("batch") };
    let body = qwen::request(call.messages, call.tools, &options).to_string().into_bytes();
    let keys = c.api_keys();
    if keys.is_empty() {
        return Err("Enter your Alibaba Cloud Model Studio (Beijing) API Key in Settings".into());
    }
    // 思考模式首字更慢，空闲上限放宽一倍
    let idle = if thinking { limit * 2 } else { limit };
    let clock = Instant::now();
    set_status(|s| {
        (s.state, s.thinking, s.error) = ("requesting", thinking, String::new());
        s.model = model.clone();
        s.upload_kb = body.len() as u64 / 1024;
        s.requests += 1;
    });
    let (mut key, mut retries) = (0usize, 0u32);
    let result = 'attempt: loop {
        let (rx, slot) = post(url.clone(), keys[key % keys.len()].clone(), body.clone(), idle);
        let mut reply = Reply { route: model.clone(), routes: 1, lanes: 1, ..Default::default() };
        let mut parser = qwen::Stream::default();
        let mut last = Instant::now();
        let mut received = false;
        let failure = loop {
            if stop() {
                slot.close();
                reply.finish = "interrupted".into();
                break 'attempt Ok(reply);
            }
            let mut ended = false;
            match rx.recv_timeout(Duration::from_millis(10)) {
                Ok(Chunk::Data(bytes)) => {
                    let events = parser.feed(&bytes);
                    if parser.started && reply.ttft == 0 {
                        reply.ttft = clock.elapsed().as_millis().max(1) as u64;
                        set_status(|s| (s.state, s.ttft_ms) = ("streaming", reply.ttft));
                    }
                    for ev in events {
                        if let Ev::Error(e) = ev {
                            slot.close();
                            break 'attempt if received { Ok(reply) } else { Err(e) };
                        }
                        if matches!(ev, Ev::Call(..)) && reply.first_action == 0 {
                            reply.first_action = clock.elapsed().as_millis().max(1) as u64;
                        }
                        received = true;
                        on(ev, &mut reply);
                    }
                    // 动作在回调里执行：执行耗时不算模型沉默
                    last = Instant::now();
                }
                Ok(Chunk::End) => ended = true,
                Ok(Chunk::Refused(status, text)) => {
                    let message = explain(status, &text);
                    // 鉴权、额度、限流：换下一把备用 Key
                    if (matches!(status, 401 | 402 | 403 | 429) || (status == 400 && text.contains("Arrearage"))) && key + 1 < keys.len() {
                        key += 1;
                        continue 'attempt;
                    }
                    if (status == 429 || status >= 500) && retries < 2 {
                        break (message, Duration::from_millis(if status == 429 { 1500 } else { 400 }));
                    }
                    break 'attempt Err(message);
                }
                Ok(Chunk::Failed(e)) => {
                    if !received && retries < 2 {
                        break (e, Duration::from_millis(300));
                    }
                    break 'attempt if reply.calls.is_empty() && !parser.complete { Err(e) } else { Ok(reply) };
                }
                Err(RecvTimeoutError::Timeout) => {
                    if last.elapsed() > idle || clock.elapsed() > idle * 4 {
                        slot.close();
                        break 'attempt if reply.calls.is_empty() { Err(format!("The model gave no answer within {} s", idle.as_secs())) } else { Ok(reply) };
                    }
                }
                Err(RecvTimeoutError::Disconnected) => ended = true,
            }
            // `[DONE]` 之后不必等服务器关流
            if ended || (parser.complete && !reply.finish.is_empty() && reply.usage[0] > 0) {
                if !parser.complete && reply.calls.is_empty() {
                    if reply.content.is_empty() && retries < 2 {
                        break ("The model stream ended early".to_string(), Duration::from_millis(300));
                    }
                    break 'attempt Err("The model stream ended early".into());
                }
                break 'attempt Ok(reply);
            }
        };
        retries += 1;
        let (_, wait) = failure;
        let until = Instant::now() + wait;
        while Instant::now() < until && !stop() {
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    match result {
        Ok(mut reply) => {
            reply.elapsed = clock.elapsed().as_millis() as u64;
            if reply.finish.is_empty() {
                reply.finish = if reply.calls.is_empty() { "stop".into() } else { "tool_calls".into() };
            }
            set_status(|s| {
                (s.state, s.elapsed_ms) = ("ready", reply.elapsed);
                s.tokens = reply.usage[0];
                s.cached = reply.usage[1];
            });
            Ok(reply)
        }
        Err(e) => {
            set_status(|s| (s.state, s.error) = ("off", e.clone()));
            Err(e)
        }
    }
}

fn limit(c: &Config) -> Duration {
    Duration::from_secs(c.int("turnTimeoutSec", 45).clamp(10, 180) as u64)
}

/// 一轮决策。工具调用的参数一写完整就交给 `sink` 执行。
pub fn turn(c: &Config, messages: &[Value], tools: &[Value], effort: Option<&str>, sink: &mut dyn Sink) -> R<Reply> {
    // `stream` 的停止检查与事件回调都要用到 sink
    let cell = std::cell::RefCell::new(sink);
    let call = Call { messages, tools, effort, max_tokens: c.int("maxTokens", 2048).clamp(256, 16384) as u32 };
    stream(c, call, &|| cell.try_borrow().is_ok_and(|s| s.stop()), limit(c), &mut |ev, reply| match ev {
        Ev::Text(t) => {
            reply.content.push_str(&t);
            cell.borrow_mut().delta("text", &t);
        }
        Ev::Reasoning(t) => {
            reply.reasoning.push_str(&t);
            cell.borrow_mut().delta("thinking", &t);
        }
        Ev::Call(name, args) => {
            if reply.calls.len() < MAX_CALLS && !reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
                let call = json!({ "id": format!("call_{}", crate::agent::new_id()), "type": "function", "function": { "name": name, "arguments": args.to_string() } });
                reply.calls.push(call.clone());
                cell.borrow_mut().tool(&call);
            }
        }
        Ev::Usage { total, cached, input, output } => reply.usage = [total, cached, input, output, 0],
        Ev::Finish(reason) => reply.finish = reason,
        Ev::Error(_) => {}
    })
}

/// 单次无工具请求（子任务、点击精确定位复核、看图回答是否）。可并行调用。
pub fn complete(c: &Config, messages: Vec<Value>, max_tokens: u32, stop: &dyn Fn() -> bool, timeout: Duration) -> R<(String, [u64; 5])> {
    let clock = Instant::now();
    let call = Call { messages: &messages, tools: &[], effort: None, max_tokens };
    let reply = stream(c, call, &|| stop() || clock.elapsed() > timeout, timeout, &mut |ev, reply| match ev {
        Ev::Text(t) => reply.content.push_str(&t),
        Ev::Usage { total, cached, input, output } => reply.usage = [total, cached, input, output, 0],
        Ev::Finish(reason) => reply.finish = reason,
        _ => {}
    })?;
    if reply.content.trim().is_empty() {
        return Err(if stop() { "stopped by user".into() } else { "timed out".into() });
    }
    Ok((reply.content, reply.usage))
}
