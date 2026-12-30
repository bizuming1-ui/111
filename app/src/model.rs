//! Qwen3.8-Flash 调用层：百炼 OpenAI 兼容接口 HTTPS(HTTP/2) + SSE 流。读线程收字节，主线程解析并在动作参数收全的瞬间执行。
//! `Live::turn`（主循环一步）与 `complete`（复核、子任务的旁路提问）。协议在 `nimbus_core::qwen`。
use crate::config::Config;
use crate::net::{self, Handle};
use crate::win::R;
use nimbus_core::space::{self, Space};
use nimbus_core::qwen::{self, Decoder, Ev, MAX_CALLS, Options, Sse, Think, Usage};
pub use nimbus_core::qwen::{Reply, Sink};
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
/// 回复在交出动作之后断流（`Reply::finish`）
pub const STREAM_LOST: &str = "stream_lost";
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
    qwen::candidates(&c.string("apiUrl", ""))
}

fn auth(key: &str) -> String {
    format!("Authorization: Bearer {key}\r\n")
}

/// 选线路并返回最快的地址。
fn route(c: &Config, key: &str) -> String {
    let urls = endpoints(c);
    let probes: Vec<String> = urls.iter().map(|u| qwen::probe_url(u)).collect();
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
        match net::request("GET", &qwen::probe_url(&url), &auth(&key), &[], 8_000, Default::default()).and_then(|r| r.body(1 << 16).map(|_| r.status)) {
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
        _ if arrears(body) || status == 402 => "Model Studio account is in arrears: top up in the Alibaba Cloud console, then retry",
        400 | 422 => "Model Studio rejected the request",
        401 => "API Key rejected: create a key at bailian.console.aliyun.com (keys are region-specific) and paste it in Settings",
        403 => "Access denied by Model Studio (is qwen3.8-flash enabled for this workspace?)",
        404 => "Model or endpoint not found (leave the endpoint blank to use dashscope.aliyuncs.com)",
        429 => "Rate limited by Model Studio",
        500 | 502 | 503 => "Model Studio is busy",
        _ => "Model Studio request failed",
    };
    format!("{hint} (HTTP {status}) {}", nimbus_core::text::cut(detail, 200)).trim().into()
}

/// 余额不足：换一把（别的账户的）Key 可能解决
fn arrears(body: &str) -> bool {
    body.contains("Arrearage") || body.contains("Insufficient Balance")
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

/// 一次任务（或一次旁路提问）的会话。连接由 WinHTTP 连接池复用；上下文缓存：显式断点 + 百炼按前缀自动命中。
#[derive(Default)]
pub struct Live;

impl Live {
    /// 一轮决策。动作一解析出来就交给 `sink` 执行。
    pub fn turn(&mut self, c: &Config, messages: &[Value], tools: &[Value], think: Think, sink: &mut dyn Sink) -> R<Reply> {
        let keys = c.api_keys();
        if keys.is_empty() {
            return Err("Enter your DashScope API Key in Settings".into());
        }
        let cache = endpoints(c).first().is_some_and(|u| qwen::is_official(u));
        let mut options = Options { think, max_tokens: c.int("maxTokens", 8192).clamp(256, 16384), single: !c.flag("batch"), hi_res: c.flag("hiRes"), cache };
        let mut request = qwen::request(messages, tools, options);
        let mut body = Arc::new(request.to_string().into_bytes());
        set_status(|s| {
            (s.state, s.error, s.upload_kb) = ("requesting", String::new(), body.len() as u64 / 1024);
            s.requests += 1;
        });
        let (mut index, mut tried) = (0, 0);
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
                Err(_) if !reply.calls.is_empty() => {
                    reply.finish = STREAM_LOST.into();
                    return Ok(reply);
                }
                Err(Fail::Key(e)) if index + 1 < keys.len() => {
                    index += 1;
                    set_status(|s| s.error = e);
                    continue;
                }
                Err(Fail::Key(e) | Fail::Other(e)) => e,
            };
            // 个别接入点（自建网关）不认识某个可选参数：去掉它重发一次
            if let Some(field) = ["reasoning_effort", "stream_options", "temperature", "preserve_thinking", "tool_stream", "parallel_tool_calls", "vl_high_resolution_images"].into_iter().find(|f| error.contains(f))
                && request.as_object_mut().is_some_and(|r| r.remove(field).is_some())
            {
                body = Arc::new(request.to_string().into_bytes());
                continue;
            }
            // 历史里的思考内容不被接受（例如中途切换过接入点）：本步关闭思考重发，任务不中断
            if error.contains("reasoning_content") && request["enable_thinking"] == true {
                request["enable_thinking"] = json!(false);
                if let Some(r) = request.as_object_mut() {
                    r.remove("reasoning_effort");
                }
                body = Arc::new(request.to_string().into_bytes());
                continue;
            }
            // 接入点的输出上限比官方小：降到通用值重发
            if error.contains("max_completion_tokens") && request["max_completion_tokens"].as_i64().is_some_and(|n| n > 16_384) {
                request["max_completion_tokens"] = json!(16_384);
                body = Arc::new(request.to_string().into_bytes());
                continue;
            }
            // 接入点不支持显式缓存标记：去掉标记重发
            if error.contains("cache_control") && options.cache {
                options.cache = false;
                request = qwen::request(messages, tools, options);
                body = Arc::new(request.to_string().into_bytes());
                continue;
            }
            if reply.content.is_empty() && !sink.stop() && let Some(wait) = qwen::retry_delay(&error, tried) {
                tried += 1;
                // 分段等待：按停止键立即生效
                let until = Instant::now() + Duration::from_millis(wait);
                while Instant::now() < until && !sink.stop() {
                    std::thread::sleep(Duration::from_millis(20));
                }
                if sink.stop() {
                    reply.finish = "interrupted".into();
                    return Ok(reply);
                }
                continue;
            }
            set_status(|s| (s.state, s.error) = ("off", error.clone()));
            return Err(error);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn attempt(&mut self, c: &Config, url: &str, key: &str, body: Arc<Vec<u8>>, think: Think, sink: &mut dyn Sink, reply: &mut Reply) -> Result<(), Fail> {
        // 深度思考允许更长的静默与总时长
        let base = c.int("turnTimeoutSec", 45).clamp(10, 180) as u64;
        let timeout = Duration::from_secs(match think {
            Think::Max => base.max(300),
            Think::High => base.max(150),
            _ => base,
        });
        let headers = format!("{}Content-Type: application/json\r\nAccept: text/event-stream\r\n", auth(key));
        let slot: Arc<Handle> = Default::default();
        let (tx, rx) = channel();
        let (url, cancel, timeout_ms) = (url.to_string(), slot.clone(), timeout.as_millis() as i32);
        let clock = Instant::now();
        // 首字节看门狗：僵死连接不必等到深度思考的长超时（最长 300 秒）
        let first_byte = Duration::from_secs(qwen::first_byte_limit_secs(base));
        let mut received = false;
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
        decoder.single = !c.flag("batch");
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
                        reply.reasoning.push_str(&t);
                        sink.delta("thinking", &t);
                    }
                    Ev::Call(name, args) => {
                        if reply.calls.len() < MAX_CALLS && !reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
                            if reply.first_action == 0 {
                                reply.first_action = clock.elapsed().as_millis().max(1) as u64;
                            }
                            let call = qwen::call(&format!("c{serial}_{}", reply.calls.len()), &name, &args);
                            reply.calls.push(call.clone());
                            sink.tool(&call);
                        }
                    }
                    Ev::Error(e) => return Err(Fail::Other(format!("Model error: {e}"))),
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
                    received = true;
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
                Ok(Msg::End) => {
                    // 有动作但服务端从未说“说完了”：连接是半路断的
                    if decoder.finish.is_empty() && !reply.calls.is_empty() {
                        reply.finish = STREAM_LOST.into();
                    }
                    break if decoder.content.is_empty() && reply.calls.is_empty() && decoder.finish.is_empty() { Err(Fail::Other("Stream ended without any output".into())) } else { Ok(()) };
                }
                Ok(Msg::Http(status, text)) => {
                    let e = explain(status, &text);
                    break Err(if matches!(status, 401 | 402 | 403 | 429) || arrears(&text) { Fail::Key(e) } else { Fail::Other(e) });
                }
                Ok(Msg::Net(e)) => break Err(Fail::Other(e)),
                Err(RecvTimeoutError::Timeout) => {
                    if !received && clock.elapsed() > first_byte {
                        cancel.close();
                        net::reset();
                        *WARMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
                        break Err(Fail::Other(format!("Network error: no data from the server within {} s (stalled connection)", first_byte.as_secs())));
                    }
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
        // 历史与日志只留模型说的话；调用本身以原生 tool_calls 写进下一轮
        reply.content = decoder.spoken();
        reply.model_calls = decoder.model_calls().to_vec();
        reply.elapsed = clock.elapsed().as_millis() as u64;
        reply.route = qwen::MODEL.into();
        if reply.finish.is_empty() {
            reply.finish = if !decoder.finish.is_empty() { decoder.finish.clone() } else if reply.calls.is_empty() { "stop".into() } else { "tool_calls".into() };
        }
        // 服务端资源不足而中止：没有任何动作时按“繁忙”重试
        if result.is_ok() && reply.finish == "insufficient_system_resource" && reply.calls.is_empty() {
            return Err(Fail::Other("Model Studio is busy (HTTP 503)".into()));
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
    crate::win::set_space(c.space());
    let screen = crate::win::screen();
    let view = nimbus_core::prompt::Screen { w: screen.w, h: screen.h, batch: c.flag("batch"), smart_wait: c.flag("smartWait"), subagents: c.flag("subagents"), interval_ms: qwen::click_interval(c.int("clickIntervalMs", 18)), guide: false, space: c.space(), ril: c.flag("ril"), os: crate::tools::os() };
    let system = nimbus_core::prompt::system(&view, "");
    let messages = [json!({ "role": "system", "content": system }), json!({ "role": "user", "content": "Connection check, no screen action: call computer_use with action=terminate, status=success and text=ok now." })];
    let clock = Instant::now();
    let halted = || clock.elapsed() > Duration::from_secs(60);
    let reply = Live.turn(c, &messages, &nimbus_core::prompt::tools(&view, &[]), Think::Off, &mut Quiet(&halted))?;
    if !reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
        return Err(format!("the model answered but no terminate action was parsed (said: {})", nimbus_core::text::cut(reply.content.trim(), 200)));
    }
    let summary = format!("OK {} ({}) works; first token {} ms, first action {} ms, tokens {}+{}, route {}", qwen::MODEL, qwen::MODEL_NAME, reply.ttft, reply.first_action, reply.usage.input, reply.usage.output, net::route());
    Ok(format!("{summary}\n  {}", calibrate(c)))
}

/// 用真实模型校准坐标系：发一张 W×H 测试图让它点红色方块，量像素误差。
/// 当前坐标空间不达标而另一种达标时自动切换并写入设置。
fn calibrate(c: &Config) -> String {
    let screen = crate::win::screen();
    let limit = space::calibration_limit(screen);
    let first = c.space();
    let other = if first == Space::Pixel { Space::Norm } else { Space::Pixel };
    let name = |s: Space| if s == Space::Pixel { "original pixels WxH" } else { "0-1000" };
    let mut notes = Vec::new();
    for s in [first, other] {
        match click_error(c, s) {
            Ok(error) if error <= limit => {
                if s != first {
                    let saved = crate::config::save(&json!({ "coordSpace": if s == Space::Pixel { "pixel" } else { "norm" } }));
                    if let Err(e) = saved {
                        return format!("coordinates: WARNING could not save the calibrated mode: {e}");
                    }
                    return format!("coordinates: WARNING {} failed ({}), switched to {} (error {error:.0} px on {}x{})", name(first), notes.join(""), name(s), screen.w, screen.h);
                }
                return format!("coordinates: calibrated, {} on {}x{}, error {error:.0} px", name(s), screen.w, screen.h);
            }
            Ok(error) => notes.push(format!("{} off by {error:.0} px; ", name(s))),
            Err(e) => notes.push(format!("{}: {e}; ", name(s))),
        }
    }
    crate::win::set_space(first);
    format!("coordinates: WARNING calibration did not pass ({}); setting kept", notes.join("").trim_end_matches("; "))
}

/// 返回模型点击位置与真实目标的像素距离。
fn click_error(c: &Config, s: Space) -> R<f64> {
    let screen = crate::win::screen();
    crate::win::set_space(s);
    let (w, h) = (screen.w, screen.h);
    let target = space::calibration_target(screen);
    let half = (h / 40).max(12);
    let mut bgra = vec![236u8; (w * h * 4) as usize];
    // 红色目标与一个蓝色干扰块
    for (cx, cy, color) in [(target.x - screen.x, target.y - screen.y, [30u8, 30, 220, 255]), (w / 4, h * 7 / 10, [200u8, 90, 20, 255])] {
        for y in (cy - half).max(0)..(cy + half).min(h) {
            for x in (cx - half).max(0)..(cx + half).min(w) {
                let i = ((y * w + x) * 4) as usize;
                bgra[i..i + 4].copy_from_slice(&color);
            }
        }
    }
    let frame = crate::win::Frame { w, h, bgra: bgra.into() };
    // 与正式任务一样缩到上传尺寸（像素坐标模式保持原图）
    let width = if s == Space::Pixel { 2560 } else { nimbus_core::image::upload_size(w, h, 2560).0 };
    let frame = crate::vision::scaled(&frame, width);
    let image = crate::vision::jpeg(&frame, 85)?;
    let view = nimbus_core::prompt::Screen { w, h, batch: false, smart_wait: false, subagents: false, interval_ms: 18, guide: false, space: s, ril: false, os: crate::tools::os() };
    let system = nimbus_core::prompt::system(&view, "");
    let size = if s == Space::Pixel { format!(" (original screen {w}x{h} px; give coordinates in these pixels)") } else { String::new() };
    let messages = [
        json!({ "role": "system", "content": system }),
        json!({ "role": "user", "content": [
            { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{image}") } },
            { "type": "text", "text": format!("Screenshot{size}. Calibration check: left_click the exact centre of the red square. One action only.") }
        ] }),
    ];
    let clock = Instant::now();
    let halted = || clock.elapsed() > Duration::from_secs(30);
    let reply = Live.turn(c, &messages, &nimbus_core::prompt::tools(&view, &[]), Think::Off, &mut Quiet(&halted))?;
    let args = reply.calls.iter().find(|x| x["function"]["name"] == "click").and_then(|x| x["function"]["arguments"].as_str()).and_then(|a| serde_json::from_str::<Value>(a).ok()).ok_or("no click in the answer")?;
    let (Some(x), Some(y)) = (args["x"].as_f64(), args["y"].as_f64()) else { return Err("no coordinate in the answer".into()) };
    Ok(space::calibration_error(s, screen, x, y))
}

/// 单次快速提问（点击定位复核、看图回答是否）：不思考。
pub fn complete(c: &Config, messages: Vec<Value>, stop: &dyn Fn() -> bool, timeout: Duration) -> R<String> {
    complete_with(c, messages, Think::Off, stop, timeout)
}

/// 单次提问，指定思考强度（子任务用深度思考）。
pub fn complete_with(c: &Config, mut messages: Vec<Value>, think: Think, stop: &dyn Fn() -> bool, timeout: Duration) -> R<String> {
    let clock = Instant::now();
    let halted = || stop() || clock.elapsed() > timeout;
    // GUI 模型默认倾向输出界面动作：旁路提问明确要求直接用文字回答
    if messages.first().is_some_and(|m| m["role"] != "system") {
        messages.insert(0, json!({ "role": "system", "content": "Answer the question directly in plain text exactly in the requested format. Do not call any tool." }));
    }
    let reply = Live.turn(c, &messages, &[], think, &mut Quiet(&halted))?;
    if reply.content.trim().is_empty() {
        return Err(if stop() { "stopped by user".into() } else { "timed out".into() });
    }
    Ok(reply.content)
}
