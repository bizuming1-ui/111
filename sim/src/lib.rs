//! 浏览器模拟器的 WASM 导出层：直接调用与 exe 相同的 nimbus-core
//! （系统提示词、工具表、请求体、SSE 解析、思考策略、风险判断、本地指令、控件吸附、卡死检测）。
use nimbus_core::geom::{Point, Rect, norm_to_px};
use nimbus_core::qwen::{self, Ev};
use nimbus_core::policy::Guard;
use nimbus_core::target::{Element, resolve};
use nimbus_core::{prompt, text};
use serde_json::{Value, json};
use std::sync::Mutex;

#[derive(Default)]
struct Sim {
    stream: qwen::Stream,
    guard: Guard,
}

static SIM: Mutex<Option<Sim>> = Mutex::new(None);

fn events(list: Vec<Ev>, approval: &str) -> Value {
    list.into_iter()
        .map(|e| match e {
            Ev::Text(t) => json!({ "kind": "text", "text": t }),
            Ev::Reasoning(t) => json!({ "kind": "reasoning", "text": t }),
            Ev::Call(name, args) => json!({ "kind": "call", "name": name, "confirm": text::risk(&name, &args, approval, ""), "args": args }),
            Ev::Usage { total, cached, input, output } => json!({ "kind": "usage", "total": total, "cached": cached, "input": input, "output": output }),
            Ev::Finish(reason) => json!({ "kind": "finish", "reason": reason }),
            Ev::Error(message) => json!({ "kind": "error", "message": message }),
        })
        .collect()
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
            json!({ "url": qwen::URL, "model": qwen::MODEL })
        }
        "system" => {
            let screen = prompt::Screen { w: v["w"].as_i64().unwrap_or(1280) as i32, h: v["h"].as_i64().unwrap_or(720) as i32, batch: true, smart_wait: true };
            json!({ "text": prompt::system(&screen, s("extras")) })
        }
        "request" => {
            let effort = qwen::think(s("thinking"), v["trouble"].as_bool().unwrap_or(false));
            let tools = prompt::schema(true);
            let url = qwen::url(s("url"));
            let options = qwen::Options { url: &url, model: s("model"), effort, max_tokens: 2048, parallel: true };
            json!({ "thinking": effort.is_some(), "url": url, "body": qwen::request(&list("messages"), &tools, &options) })
        }
        "stream_start" => {
            sim.stream = qwen::Stream::default();
            json!({})
        }
        "stream_feed" => json!({ "events": events(sim.stream.feed(s("chunk").as_bytes()), approval) }),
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
