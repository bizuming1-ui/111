//! 浏览器模拟器的 WASM 导出层：直接调用与 exe 相同的 nimbus-core
//! （MOSS 协议、系统提示词、工具表、历史同步、事件解析、回合结束判定、风险判断、本地指令、控件吸附、卡死检测）。
use nimbus_core::geom::{Point, Rect, norm_to_px};
use nimbus_core::moss::{self, Ev, History, Parser, Round};
use nimbus_core::policy::Guard;
use nimbus_core::target::{Element, resolve};
use nimbus_core::{prompt, text};
use serde_json::{Value, json};
use std::sync::Mutex;

#[derive(Default)]
struct Sim {
    history: History,
    parser: Parser,
    round: Round,
    guard: Guard,
}

static SIM: Mutex<Option<Sim>> = Mutex::new(None);

impl Sim {
    /// 一条服务端消息 → 需要回发的回执、要执行的动作、文字、状态。
    fn receive(&mut self, raw: &str, approval: &str) -> Value {
        let (mut send, mut calls, mut text_out, mut notes) = (Vec::new(), Vec::new(), String::new(), Vec::new());
        for ev in self.parser.parse(raw) {
            if let Some(ack) = self.parser.ack(&ev) {
                send.push(ack);
            }
            self.round.feed(&ev);
            match ev {
                Ev::Attached(_) => notes.push(json!({ "kind": "attached" })),
                Ev::Configured(e) => notes.push(json!({ "kind": "configured", "error": e })),
                Ev::Written(id) => notes.push(json!({ "kind": "written", "callId": id })),
                Ev::Text(t) => text_out += &t,
                Ev::Call { call_id, name, arguments } => {
                    self.history.issued(&call_id);
                    for c in moss::local_calls(&call_id, &name, &arguments) {
                        let n = c["function"]["name"].as_str().unwrap_or("").to_string();
                        let args: Value = serde_json::from_str(c["function"]["arguments"].as_str().unwrap_or("")).unwrap_or_default();
                        calls.push(json!({ "id": c["id"], "name": n, "args": args, "raw": c["function"]["arguments"], "confirm": text::risk(&n, &args, approval, "") }));
                    }
                }
                Ev::Closed(usage) => notes.push(json!({ "kind": "closed", "usage": usage })),
                Ev::Error { code, message } => notes.push(json!({ "kind": "error", "code": code, "message": message })),
                _ => {}
            }
        }
        json!({ "send": send, "calls": calls, "text": text_out, "notes": notes })
    }
}

fn handle(v: &Value) -> Value {
    let mut guard = SIM.lock().unwrap_or_else(|e| e.into_inner());
    let sim = guard.get_or_insert_with(Sim::default);
    let s = |k: &str| v[k].as_str().unwrap_or("");
    let approval = v["approval"].as_str().unwrap_or("smart");
    let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    match s("op") {
        "reset" => {
            *sim = Sim::default();
            json!({ "url": moss::url(""), "model": moss::MODEL })
        }
        "system" => {
            let screen = prompt::Screen { w: v["w"].as_i64().unwrap_or(1280) as i32, h: v["h"].as_i64().unwrap_or(720) as i32, batch: true, smart_wait: true };
            json!({ "text": prompt::system(&screen, s("extras")) })
        }
        "open" => json!({ "send": [moss::attach()] }),
        "media" => json!({ "send": moss::media() }),
        // 无状态重放：`answers` 是目前为止每条 session.update 的回执（null 接受 / 原因 拒绝）
        "configure" => {
            let answers = list("answers");
            let mut next = answers.iter().map(|a| a.as_str().map(String::from));
            let tools = moss::tools(&prompt::schema(v["subagents"].as_bool().unwrap_or(true)), true);
            let mut profile = moss::Profile::default();
            match moss::configure(s("system"), &tools, &mut profile, |session| next.next().ok_or(session)) {
                Err(session) => json!({ "send": [{ "action": "session.update", "session": session }] }),
                Ok(Ok(notes)) => json!({ "done": true, "notes": notes, "toolLevel": profile.tools }),
                Ok(Err(r)) => json!({ "failed": r.field, "reason": r.reason }),
            }
        }
        "sync" => {
            let batch = sim.history.sync(&list("messages"), moss::careful(s("thinking"), v["trouble"].as_bool().unwrap_or(false)));
            json!({ "send": batch.events, "callIds": batch.call_ids })
        }
        "respond" => {
            let ids: Vec<String> = list("callIds").iter().filter_map(|x| x.as_str().map(String::from)).collect();
            let event_id = s("eventId");
            sim.round = Round::new(event_id);
            let event = if ids.is_empty() { moss::respond("Act now on the latest task and screenshot by calling tools. Call task_done only when the result is visible.", event_id) } else { moss::respond_calls(&ids, event_id) };
            json!({ "send": [event] })
        }
        "receive" => sim.receive(s("message"), approval),
        "finished" => {
            let done = sim.round.finished(v["quietMs"].as_u64().unwrap_or(0));
            if done {
                sim.history.replied();
            }
            json!({ "done": done })
        }
        "close" => json!({ "send": [moss::close()] }),
        "risk" => json!({ "reason": text::risk(s("name"), &v["args"], approval, s("process")) }),
        "instant" => match text::instant(s("task")) {
            Some((name, args)) => json!({ "name": name, "args": args }),
            None => Value::Null,
        },
        "resolve" => {
            let (w, h) = (v["w"].as_i64().unwrap_or(1280) as i32, v["h"].as_i64().unwrap_or(720) as i32);
            let elements: Vec<Element> = serde_json::from_value(v["elements"].clone()).unwrap_or_default();
            let p: Point = norm_to_px(Rect::new(0, 0, w, h), v["x"].as_f64().unwrap_or(0.0), v["y"].as_f64().unwrap_or(0.0));
            json!({ "raw": p, "result": resolve(p, v["target"].as_str(), &elements, h) })
        }
        "guard" => {
            let found = sim.guard.step(s("tool"), s("args"), s("observation"), v["ratio"].as_f64().unwrap_or(-1.0));
            json!({ "hint": found.map(|f| Guard::hint(&f)) })
        }
        _ => json!({ "error": "unknown op" }),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// 读入 `len` 字节 JSON（来自 `alloc`，这里收回），返回 `[u32 长度][JSON]` 的指针，由调用方用 `release` 释放。
/// # Safety
/// `ptr` 必须来自 `alloc(len)` 且已写满。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call(ptr: *mut u8, len: usize) -> *mut u8 {
    let input = unsafe { Vec::from_raw_parts(ptr, len, len) };
    let v: Value = serde_json::from_slice(&input).unwrap_or_default();
    let out = handle(&v).to_string().into_bytes();
    let mut framed = (out.len() as u32).to_le_bytes().to_vec();
    framed.extend(out);
    Box::into_raw(framed.into_boxed_slice()) as *mut u8
}

/// # Safety
/// `ptr` 必须是 `call` 的返回值，`len` 是其中记录的 JSON 长度。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn release(ptr: *mut u8, len: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len + 4)) });
}
