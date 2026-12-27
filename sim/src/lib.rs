//! 浏览器模拟器的 WASM 导出层：直接调用与 exe 相同的 nimbus-core。
mod live;

use nimbus_core::geom::*;
use nimbus_core::patch::{self, Gray};
use nimbus_core::race::virtual_net::{Fate, Recorder, VirtualNet};
use nimbus_core::race::{self, Level, Policy};
use nimbus_core::sse::{Ev, Sse};
use nimbus_core::target::{Element, legacy_resolve, resolve};
use nimbus_core::stream;
use nimbus_core::text;
use nimbus_core::translator::{FrameGate, Out, Request, Translator};
use serde_json::{Value, json};

#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(len);
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}

/// # Safety
/// `ptr` 必须来自 `alloc(len)`。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn dealloc(ptr: *mut u8, len: usize) {
    drop(unsafe { Vec::from_raw_parts(ptr, 0, len) });
}

/// 点击前画面复核（与 exe 的 `verify` 同一函数）。两张 BGRA/RGBA 图直接在线性内存里比较。
/// 返回 `[0]` 同一目标、`[1, dx, dy]` 已移动、`[2]` 内容换了，写入 `out`。
/// # Safety
/// `old`、`new` 各指向 `w*h*4` 字节，`out` 指向 3 个 i32。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn verify_pixels(old: *const u8, new: *const u8, w: i32, h: i32, x: i32, y: i32, radius: i32, out: *mut i32) {
    let len = (w * h * 4) as usize;
    let (old, new, out) = unsafe { (std::slice::from_raw_parts(old, len), std::slice::from_raw_parts(new, len), std::slice::from_raw_parts_mut(out, 3)) };
    out.copy_from_slice(&match patch::check_bgra((w, h), old, new, Point { x, y }, radius) {
        patch::Verdict::Same => [0, 0, 0],
        patch::Verdict::Moved { dx, dy } => [1, dx, dy],
        patch::Verdict::Changed => [2, 0, 0],
    });
}

static GATE: std::sync::Mutex<Option<FrameGate>> = std::sync::Mutex::new(None);

/// 重建翻译官的送帧判定器。
#[unsafe(no_mangle)]
pub extern "C" fn gate_reset(fps: u32) {
    *GATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(FrameGate::new(1000 / fps.clamp(1, 8) as u64));
}

/// 与 exe 相同的 `FrameGate::offer`：这张缩略图要不要送给翻译官。
/// # Safety
/// `small` 指向 `len` 字节。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gate_offer(now_ms: f64, small: *const u8, len: usize) -> i32 {
    let small = unsafe { std::slice::from_raw_parts(small, len) };
    GATE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| FrameGate::new(500)).offer(now_ms as u64, small) as i32
}

fn handle(v: &Value) -> Value {
    let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
    let screen = Rect::new(0, 0, n("w") as i32, n("h") as i32);
    if v["op"].as_str().is_some_and(|op| op.starts_with("live_")) {
        return live::handle(v);
    }
    match v["op"].as_str().unwrap_or("") {
        // 原版与新版对同一模型坐标的落点
        "click" => {
            let elements: Vec<Element> = serde_json::from_value(v["elements"].clone()).unwrap_or_default();
            let (nx, ny) = (n("nx"), n("ny"));
            let p = norm_to_px(screen, nx, ny);
            let r = resolve(p, v["target"].as_str(), &elements, screen.h);
            let old = legacy_resolve(norm_to_px(screen, nx.round(), ny.round()), &elements, screen.h);
            let exact = |q: Point| Point { x: windows_absolute_to_px(px_to_absolute(q.x, 0, screen.w), 0, screen.w), y: windows_absolute_to_px(px_to_absolute(q.y, 0, screen.h), 0, screen.h) };
            let rounded = |q: Point| Point { x: windows_absolute_to_px(legacy_absolute(q.x, 0, screen.w), 0, screen.w), y: windows_absolute_to_px(legacy_absolute(q.y, 0, screen.h), 0, screen.h) };
            json!({ "raw": p, "point": exact(r.point), "how": r.how, "element": r.element, "legacy": rounded(old) })
        }
        "norm" => {
            let (x, y) = px_to_norm(screen, Point { x: n("x") as i32, y: n("y") as i32 });
            json!({ "nx": x, "ny": y })
        }
        "mapping" => {
            let size = n("size") as i32;
            let bad = |f: fn(i32, i32, i32) -> i32| (0..size).filter(|&p| windows_absolute_to_px(f(p, 0, size), 0, size) != p).count();
            json!({ "size": size, "legacyWrong": bad(legacy_absolute), "newWrong": bad(px_to_absolute) })
        }
        "command" => {
            let task = v["task"].as_str().unwrap_or("");
            let approval = v["approval"].as_str().unwrap_or("smart");
            match text::instant(task) {
                Some((name, args)) => json!({ "route": "local", "tool": name, "args": args, "confirm": text::risk(name, &args, approval, "") }),
                None => json!({ "route": "model", "confirm": text::risk("run_powershell", &json!({ "command": task }), "auto", "") }),
            }
        }
        // 边想边做：从尚未写完的 act 参数里取出已完整的步骤
        "act" => {
            let steps: Vec<Value> = stream::complete_steps(v["partial"].as_str().unwrap_or(""))
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let call = stream::step_to_call("call", i, s);
                    let name = call["function"]["name"].as_str().unwrap_or("").to_string();
                    let args: Value = serde_json::from_str(call["function"]["arguments"].as_str().unwrap_or("{}")).unwrap_or_default();
                    let confirm = text::risk(&name, &args, v["approval"].as_str().unwrap_or("smart"), "");
                    json!({ "name": name, "args": args, "confirm": confirm, "runnable": name != "act" })
                })
                .collect();
            json!({ "steps": steps })
        }
        // 视频流抽帧：与 exe 相同的取样规则
        "clip" => {
            let times: Vec<u64> = v["times"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
            match stream::sample_clip(&times, v["now"].as_u64().unwrap_or(0), v["max"].as_u64().unwrap_or(8) as usize) {
                Some(c) => json!({ "frames": c.frames, "fps": c.fps }),
                None => json!({ "frames": null }),
            }
        }
        // 翻译官给出的控件文字 → 本次控件树里的编号
        "label" => {
            let elements: Vec<Element> = serde_json::from_value(v["elements"].clone()).unwrap_or_default();
            json!({ "element": nimbus_core::target::find_label(v["label"].as_str().unwrap_or(""), &elements) })
        }
        // 与 exe 相同的调度循环，网络换成虚拟时钟
        "race" => race_run(v),
        // 与 exe 相同的 SSE 解析器：逐行喂入，看每个动作在第几行就能执行
        "sse" => {
            let mut sse = Sse::new(1);
            let lines: Vec<Value> = v["lines"].as_array().into_iter().flatten().filter_map(Value::as_str).map(|line| {
                let data = line.trim().strip_prefix("data:").map_or("", str::trim);
                let events: Vec<Value> = sse.feed(data).into_iter().map(|e| match e {
                    Ev::Reasoning(t) => json!({ "kind": "thinking", "text": t }),
                    Ev::Text(t) => json!({ "kind": "text", "text": t }),
                    Ev::Pending => json!({ "kind": "pending" }),
                    Ev::Tool(c) => json!({ "kind": "tool", "calls": stream::expand(&c) }),
                    Ev::Usage(u) => json!({ "kind": "usage", "total": u[0] }),
                    Ev::Done(f) => json!({ "kind": "done", "text": f }),
                    Ev::Error(s, m) => json!({ "kind": "error", "text": format!("HTTP {s} {m}") }),
                }).collect();
                json!(events)
            }).collect();
            json!({ "lines": lines })
        }
        // 与 exe 相同的翻译官状态机：虚拟时钟 + 虚拟实时接口
        "translator" => translator_run(v),
        _ => json!({ "error": "unknown op" }),
    }
}

/// 输入：fps、duration、changes（画面变化时刻）、asks（提问时刻）、latency（首个结论耗时）。
fn translator_run(v: &Value) -> Value {
    let int = |k: &str, d: u64| v[k].as_u64().unwrap_or(d);
    let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(Value::as_u64).collect::<Vec<_>>();
    let fps = int("fps", 2).clamp(1, 8);
    let duration = int("duration", 10_000).min(120_000);
    let latency = int("latency", 700).min(30_000);
    let (changes, asks) = (list("changes"), list("asks"));
    let mut t = Translator::new(1000 / fps);
    let mut server: Vec<(u64, Value)> = Vec::new();
    let mut log = Vec::new();
    let mut ids = 0u64;
    let mut swap_at = None;
    for now in (0..=duration).step_by(10) {
        let within = |x: &u64| *x >= now && *x < now + 10;
        let mut outs = Vec::new();
        for _ in changes.iter().filter(|x| within(x)) {
            outs.extend(t.frame(now, "frame".into()));
        }
        for _ in asks.iter().filter(|x| within(x)) {
            ids += 1;
            log.push(json!({ "t": now, "kind": "ask", "id": ids }));
            outs.extend(t.request(now, ids, Request::Ask { instructions: "verify".into(), tools: vec![] }));
        }
        while let Some(i) = server.iter().position(|e| e.0 <= now) {
            let (_, event) = server.remove(i);
            outs.extend(t.server(now, &event));
        }
        outs.extend(t.tick(now));
        if t.can_swap() && swap_at.is_some_and(|at| now >= at) {
            swap_at = None;
            log.push(json!({ "t": now, "kind": "swapped" }));
            outs.extend(t.connected(now));
        }
        for out in outs {
            match out {
                Out::Send(m) => {
                    let m: Value = serde_json::from_str(&m).unwrap_or_default();
                    match m["type"].as_str().unwrap_or("") {
                        "input_image_buffer.append" => log.push(json!({ "t": now, "kind": "frame" })),
                        "response.create" => {
                            server.push((now + latency, json!({ "type": "response.function_call_arguments.done", "call_id": "c", "name": "report_screen", "arguments": "{\"state\":\"ready\",\"outcome\":\"succeeded\"}" })));
                            server.push((now + latency + 250, json!({ "type": "response.done" })));
                        }
                        "response.cancel" => {
                            server.clear();
                            server.push((now + 60, json!({ "type": "response.done" })));
                            log.push(json!({ "t": now, "kind": "cancel" }));
                        }
                        _ => {}
                    }
                }
                Out::Reply(id, a) => log.push(json!({ "t": now, "kind": if a.error.is_empty() { "verdict" } else { "dropped" }, "id": id, "latency": a.latency, "error": a.error })),
                Out::Reconnect => log.push(json!({ "t": now, "kind": "reconnect" })),
                Out::Standby => {
                    swap_at = Some(now + 400);
                    log.push(json!({ "t": now, "kind": "standby" }));
                }
            }
        }
    }
    json!({ "log": log, "frames": t.frames_sent })
}

fn race_run(v: &Value) -> Value {
    let int = |k: &str, d: u64| v[k].as_u64().unwrap_or(d);
    let fates = v["fates"].as_array().into_iter().flatten().map(|f| {
        let ms = f["ms"].as_u64().unwrap_or(1000).min(600_000);
        match f["kind"].as_str() {
            Some("reply") => Fate::Reply(ms),
            Some("fail") => Fate::Fail(ms, f["status"].as_u64().unwrap_or(500) as u32),
            _ => Fate::Silent,
        }
    }).collect();
    let stall_ms = int("stallMs", 45_000).clamp(5_000, 600_000);
    let policy = Policy { race: int("race", 2).clamp(1, 4) as usize, hedge_ms: int("hedgeMs", 800), adaptive: true, stall_ms, rescue_ms: int("rescueMs", 15_000) };
    let mut net = VirtualNet::new(fates, stall_ms);
    net.stale = v["stale"].as_bool().unwrap_or(false);
    let mut sink = Recorder::default();
    let ids = vec!["qwen3.8-flash".to_string()];
    let mut messages = vec![json!({ "role": "user", "content": "task" })];
    let result = race::run(&mut net, policy, &ids, &ids, &mut messages, &mut sink);
    let lanes: Vec<Value> = net.opened.iter().map(|o| {
        let level = match o.level { Level::Full => "full", Level::NoVideo => "no-video", Level::Light => "light" };
        json!({ "lane": o.lane, "at": o.at, "level": level, "fresh": o.fresh, "closed": o.closed })
    }).collect();
    match result {
        Ok(r) => json!({ "ok": true, "ttft": r.ttft, "elapsed": r.elapsed, "lanes": lanes, "notes": sink.notes, "tools": sink.tools }),
        Err(e) => json!({ "ok": false, "error": e, "elapsed": net.now, "lanes": lanes, "notes": sink.notes }),
    }
}

/// 输入 UTF-8 JSON，返回 [4 字节长度][JSON]。
///
/// # Safety
/// `ptr/len` 必须指向有效内存。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn call(ptr: *const u8, len: usize) -> *mut u8 {
    let input = unsafe { std::slice::from_raw_parts(ptr, len) };
    let out = serde_json::from_slice::<Value>(input).map(|v| handle(&v)).unwrap_or_else(|e| json!({ "error": e.to_string() })).to_string();
    let mut buf = Vec::with_capacity(out.len() + 4);
    buf.extend_from_slice(&(out.len() as u32).to_le_bytes());
    buf.extend_from_slice(out.as_bytes());
    Box::into_raw(buf.into_boxed_slice()) as *mut u8
}

/// 点击前复核（两帧灰度图）。返回 [kind, dx, dy]：0 相同，1 平移，2 已改变。
///
/// # Safety
/// 两个指针都必须指向 w*h 字节。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn verify(old: *const u8, new: *const u8, w: i32, h: i32, x: i32, y: i32, out: *mut i32) {
    let load = |p| Gray { w, h, data: unsafe { std::slice::from_raw_parts(p, (w * h) as usize) }.to_vec() };
    let r = match patch::check(&load(old), &load(new), Point { x, y }, 260) {
        patch::Verdict::Same => [0, 0, 0],
        patch::Verdict::Moved { dx, dy } => [1, dx, dy],
        patch::Verdict::Changed => [2, 0, 0],
    };
    unsafe { std::ptr::copy_nonoverlapping(r.as_ptr(), out, 3) };
}
