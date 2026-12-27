//! 唯一模型 MOSS-VL-Realtime-1.0 的调用层。对上保持原接口（`turn` / `complete`），
//! 模型没有原生工具调用，回答里逐行的 JSON 动作在这里解析成工具调用。
use crate::config::Config;
use crate::vl::{self, Ask};
use crate::win::R;
use base64::{Engine, engine::general_purpose::STANDARD as B64};
pub use nimbus_core::vl::{Reply, Sink};
use nimbus_core::vl::{Actions, Ev, MODEL, can_run_early, clean, compose, conversation_key, last_image};
use serde_json::{Value, json};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant};

/// 一次回复最多执行的动作数（防止模型复读）
const MAX_CALLS: usize = 12;

pub fn preconnect(c: &Config) {
    vl::warm(c);
}

/// 一轮决策。动作对象一写完就交给 `sink` 执行（边看边做）。
pub fn turn(c: &Config, messages: &mut Vec<Value>, tools: &[Value], sink: &mut dyn Sink) -> R<Reply> {
    let full = compose(messages, tools, true);
    let next = compose(messages, tools, false);
    let key = conversation_key(messages).max(1);
    let still = messages.last().filter(|m| m.to_string().contains("zoomed view")).and_then(last_image).and_then(|s| B64.decode(s).ok());
    let limit = Duration::from_secs(c.int("turnTimeoutSec", 45).clamp(10, 180) as u64);
    let clock = Instant::now();
    let mut retried = false;
    'session: loop {
        let (tx, rx) = channel();
        vl::ask(c, Ask { full: full.clone(), next: next.clone(), key: Some(key), still: still.clone(), events: tx.clone() });
        let mut reply = Reply { route: MODEL.into(), routes: 1, lanes: 1, ..Default::default() };
        let mut actions = Actions::default();
        let (mut deferred, mut nudged) = (false, false);
        let mut last_delta = Instant::now();
        let mut ended: Option<Instant> = None;
        loop {
            if sink.stop() {
                reply.finish = "interrupted".into();
                break;
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok(Ev::Delta(d)) => {
                    let d = clean(&d);
                    if d.is_empty() {
                        continue;
                    }
                    if reply.ttft == 0 {
                        reply.ttft = clock.elapsed().as_millis().max(1) as u64;
                    }
                    last_delta = Instant::now();
                    ended = None;
                    reply.content.push_str(&d);
                    sink.delta("text", &d);
                    for (name, args) in actions.feed(&d) {
                        if reply.calls.len() >= MAX_CALLS || reply.calls.iter().any(|x| x["function"]["name"] == "task_done") {
                            break;
                        }
                        let call = json!({ "id": format!("vl_{}", crate::agent::new_id()), "type": "function", "function": { "name": name, "arguments": args.to_string() } });
                        deferred |= !can_run_early(&name, &args);
                        reply.calls.push(call.clone());
                        if !deferred {
                            sink.tool(&call);
                        }
                    }
                    if reply.calls.len() >= MAX_CALLS {
                        break;
                    }
                }
                Ok(Ev::End) => ended = Some(Instant::now()),
                Ok(Ev::Usage { total, input, output }) => reply.usage = [total, 0, input, output, 0],
                Ok(Ev::Closed(why)) => {
                    if !reply.calls.is_empty() {
                        break;
                    }
                    // 连接断了：换新会话重发一次（完整提示）
                    if !retried && reply.content.is_empty() {
                        retried = true;
                        std::thread::sleep(Duration::from_millis(400));
                        continue 'session;
                    }
                    return Err(why);
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => {
                    let quiet = last_delta.elapsed();
                    let done_writing = !actions.open();
                    // 有动作且回答段已结束（或停笔 1.5 秒）即可执行；纯文字多等一会儿看有没有下文
                    if !reply.calls.is_empty() && done_writing && (ended.is_some() || quiet > Duration::from_millis(1500)) {
                        break;
                    }
                    if reply.calls.is_empty() && !reply.content.is_empty() && ended.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) {
                        break;
                    }
                    if !nudged && reply.content.is_empty() && quiet > Duration::from_secs(8) {
                        nudged = true;
                        let again = "Do not stay silent. Reply now with the next action as one JSON line, or task_done if the screen shows the task is complete.".to_string();
                        vl::ask(c, Ask { full: format!("{full}\n{again}"), next: again, key: Some(key), still: still.clone(), events: tx.clone() });
                        last_delta = Instant::now();
                    }
                    if clock.elapsed() > limit {
                        if reply.content.is_empty() {
                            vl::finish();
                            return Err(format!("MOSS-VL gave no answer within {} s", limit.as_secs()));
                        }
                        break;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Err("MOSS session thread stopped".into()),
            }
        }
        vl::finish();
        if reply.finish.is_empty() {
            reply.finish = if reply.calls.is_empty() { "stop".into() } else { "tool_calls".into() };
        }
        reply.elapsed = clock.elapsed().as_millis() as u64;
        return Ok(reply);
    }
}

/// 单次无工具请求（子任务、点击精确定位复核）。账号只有 1 路会话，所以复用同一条。
pub fn complete(c: &Config, messages: Vec<Value>, _max_tokens: u32, stop: &dyn Fn() -> bool, timeout: Duration) -> R<(String, [u64; 5])> {
    let still = messages.last().and_then(last_image).and_then(|s| B64.decode(s).ok());
    let prompt = format!("[Side question: answer it directly in plain text or the JSON it asks for; do not output actions]\n{}", compose(&messages, &[], true));
    let (tx, rx) = channel();
    vl::ask(c, Ask { full: prompt.clone(), next: prompt, key: None, still, events: tx });
    let (mut text, mut usage) = (String::new(), [0; 5]);
    let clock = Instant::now();
    let mut last = Instant::now();
    let result = loop {
        if stop() {
            break Err("stopped by user".into());
        }
        if clock.elapsed() > timeout {
            break if text.is_empty() { Err("timed out".into()) } else { Ok(()) };
        }
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(Ev::Delta(t)) => {
                text.push_str(&clean(&t));
                last = Instant::now();
            }
            Ok(Ev::Usage { total, input, output }) => usage = [total, 0, input, output, 0],
            Ok(Ev::End) if !text.trim().is_empty() => break Ok(()),
            Ok(Ev::Closed(why)) => break Err(why),
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) if !text.is_empty() && last.elapsed() > Duration::from_millis(1500) => break Ok(()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => break Err("connection lost".into()),
        }
    };
    vl::finish();
    result.map(|()| (text, usage))
}
