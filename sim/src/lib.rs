//! 浏览器模拟器的 WASM 导出层：直接调用与 exe 相同的 nimbus-core（协议状态机、动作解析、风险判断、本地指令）。
use nimbus_core::text;
use nimbus_core::vl::{self, Actions, Driver, Ev, Out};
use serde_json::{Value, json};
use std::sync::Mutex;

struct Sim {
    driver: Driver,
    actions: Actions,
}

static SIM: Mutex<Option<Sim>> = Mutex::new(None);

fn outputs(out: Vec<Out>) -> Vec<Value> {
    out.into_iter()
        .map(|o| match o {
            Out::Text(t) => serde_json::from_str(&t).unwrap_or(Value::Null),
            Out::Binary(b) => json!({ "binary": b.len() }),
        })
        .collect()
}

fn handle(v: &Value) -> Value {
    let mut guard = SIM.lock().unwrap_or_else(|e| e.into_inner());
    let sim = guard.get_or_insert_with(|| Sim { driver: Driver::new(768), actions: Actions::default() });
    let now = v["now"].as_u64().unwrap_or(0);
    match v["op"].as_str().unwrap_or("") {
        "reset" => {
            *sim = Sim { driver: Driver::new(768), actions: Actions::default() };
            json!({ "url": vl::URL, "model": vl::MODEL })
        }
        "ask" => {
            sim.actions = Actions::default();
            sim.driver.ask(v["prompt"].as_str().unwrap_or("").into());
            json!({})
        }
        "finish" => {
            sim.driver.finish();
            json!({})
        }
        "tick" => {
            let due = sim.driver.wants_frame(now, v["changed"].as_bool().unwrap_or(false), v["fps"].as_u64().unwrap_or(4) as u32);
            let out = if due { sim.driver.frame(now, vec![0; v["bytes"].as_u64().unwrap_or(1) as usize]) } else { vec![] };
            json!({ "send": outputs(out), "frames": sim.driver.frames })
        }
        "server" => {
            let (out, events) = sim.driver.on_message(&v["message"].to_string());
            let mut calls = Vec::new();
            let events: Vec<Value> = events
                .into_iter()
                .map(|e| match e {
                    Ev::Ready => json!({ "kind": "ready" }),
                    Ev::Delta(d) => {
                        let d = vl::clean(&d);
                        for (name, args) in sim.actions.feed(&d) {
                            calls.push(json!({ "name": name, "args": args, "early": vl::can_run_early(&name, &args) }));
                        }
                        json!({ "kind": "delta", "text": d })
                    }
                    Ev::End => json!({ "kind": "end" }),
                    Ev::Silence => json!({ "kind": "silence" }),
                    Ev::Usage { total, .. } => json!({ "kind": "usage", "total": total }),
                    Ev::Closed(why) => json!({ "kind": "closed", "why": why }),
                })
                .collect();
            json!({ "send": outputs(out), "events": events, "calls": calls, "frames": sim.driver.frames })
        }
        // 直接解析一段模型输出：动作、归一化后的参数、确认原因
        "parse" => {
            let approval = v["approval"].as_str().unwrap_or("smart");
            let calls: Vec<Value> = Actions::default()
                .feed(&vl::clean(v["text"].as_str().unwrap_or("")))
                .into_iter()
                .map(|(name, args)| json!({ "name": name, "early": vl::can_run_early(&name, &args), "confirm": text::risk(&name, &args, approval, ""), "args": args }))
                .collect();
            json!({ "calls": calls })
        }
        "risk" => {
            let reason = text::risk(v["name"].as_str().unwrap_or(""), &v["args"], v["approval"].as_str().unwrap_or("smart"), v["process"].as_str().unwrap_or(""));
            json!({ "reason": reason })
        }
        "instant" => match text::instant(v["task"].as_str().unwrap_or("")) {
            Some((name, args)) => json!({ "name": name, "args": args }),
            None => Value::Null,
        },
        "compose" => json!({ "prompt": vl::compose(v["messages"].as_array().map_or(&[][..], |m| m), v["tools"].as_array().map_or(&[][..], |t| t), v["fresh"].as_bool().unwrap_or(true)) }),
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
