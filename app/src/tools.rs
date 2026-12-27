//! 工具定义与执行。点击流水线：语义锁定 → 实时位置/遮挡 → 放大复核 → 画面复核与跟随 → 像素校验 → 反应检测。
use crate::config::Config;
use crate::uia::{Tree, Ui};
use crate::vision;
use crate::win::{self, Frame, R};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use nimbus_core::geom::{Point, Rect, norm_to_px, zoom_to_px};
use nimbus_core::patch::{self, Verdict};
use nimbus_core::target::{How, resolve};
use nimbus_core::text::{self, cut};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
}

fn function(name: &str, description: &str, properties: Value, required: &[&str]) -> Value {
    json!({ "type": "function", "function": { "name": name, "description": description, "parameters": { "type": "object", "properties": properties, "required": required } } })
}

pub fn schema(omni: bool, subagents: bool, batch: bool) -> Vec<Value> {
    let int = json!({ "type": "integer" });
    let s = json!({ "type": "string" });
    let b = json!({ "type": "boolean" });
    let sensitive = json!({ "type": "boolean", "description": "true if this sends a message, pays, deletes, submits a form or is irreversible" });
    let xy = json!({ "type": "number", "description": "Normalized 0-1000 coordinate; one decimal allowed" });
    let mods = json!({ "type": "array", "items": { "type": "string", "enum": ["ctrl", "shift", "alt", "win"] }, "description": "Modifier keys held during the action, e.g. ctrl multi-select, shift range" });
    let target = json!({ "type": "string", "description": "Visible label or short description of exactly what you are clicking, e.g. 'Save' or 'red close icon'. Used to lock onto the real control" });
    let view = json!({ "type": "string", "enum": ["screen", "zoom"], "description": "zoom = x,y are 0-1000 inside the last zoomed image (most precise for tiny targets)" });
    let mut t = vec![
        function("observe", "Take a new screenshot and read the accessibility tree", json!({}), &[]),
        function("zoom", "Zoom a screen region at native resolution; the yellow ruler shows full-screen coordinates. Use before clicking tiny or unreadable targets", json!({ "x1": xy, "y1": xy, "x2": xy, "y2": xy }), &["x1", "y1", "x2", "y2"]),
        function("click", "Click. Prefer element numbers; use x,y only when no suitable element exists. Always give target.", json!({
            "element": { "type": "integer", "description": "Element number from the accessibility tree" }, "x": xy, "y": xy, "target": target, "view": view,
            "button": { "type": "string", "enum": ["left", "right", "middle"] }, "count": { "type": "integer", "description": "2 = double click, 3 = triple click (select line)" }, "modifiers": mods, "sensitive": sensitive
        }), &["target"]),
        function("hover", "Hover to open menus, tooltips or hover-only buttons", json!({ "element": int, "x": xy, "y": xy, "target": target, "view": view, "ms": { "type": "integer", "description": "Hover ms, default 600, max 5000" } }), &[]),
        function("type_text", "Type text (any language, multi-line). If element is given it is clicked first.", json!({ "text": s, "element": int, "x": xy, "y": xy, "target": target, "view": view, "clear": { "type": "boolean", "description": "Select all and clear first" }, "press_enter": b, "sensitive": sensitive }), &["text"]),
        function("press_keys", "Press keys, e.g. enter, ctrl+s, alt+tab, win, win+r. Multiple combos run in order.", json!({ "keys": { "type": "array", "items": s }, "sensitive": sensitive, "hold_ms": { "type": "integer", "description": "Hold ms, max 5000, usually omitted" } }), &["keys"]),
        function("scroll", "Scroll at a position", json!({ "x": xy, "y": xy, "element": int, "direction": { "type": "string", "enum": ["up", "down", "left", "right"] }, "amount": { "type": "integer", "description": "Wheel notches, default 5" }, "modifiers": mods }), &["direction"]),
        function("drag", "Drag with left button from start to end (element number or coordinates for each)", json!({ "from_element": int, "to_element": int, "from_x": xy, "from_y": xy, "to_x": xy, "to_y": xy, "modifiers": mods, "sensitive": sensitive }), &[]),
        function("open_app", "Launch an app, URL or file directly (much faster than Start menu). e.g. notepad, calc, mspaint, explorer, msedge, https://…, ms-settings:", json!({ "target": s, "arguments": s }), &["target"]),
        function("list_windows", "List open windows", json!({}), &[]),
        function("focus_window", "Focus the window whose title contains the text (or process name matches)", json!({ "title": s }), &["title"]),
        function("run_powershell", "Run a PowerShell 7 command and return its output; for files and system info without GUI.", json!({ "command": s }), &["command"]),
        function("wait", "Wait for the UI", json!({ "ms": { "type": "integer", "description": "Milliseconds, max 10000" } }), &["ms"]),
        function("watch", "Watch the screen for a while (video, animation, progress, installs); returns key frames in order and how much changed", json!({ "seconds": { "type": "integer", "description": "Seconds, 1-15" } }), &["seconds"]),
        function("wait_for", "Wait until an element containing the text appears (use instead of blind waiting)", json!({ "text": s, "timeout_ms": { "type": "integer", "description": "Max wait ms, default 5000, max 15000" } }), &["text"]),
        function("load_skill", "Load the full guide of a skill listed in the system prompt", json!({ "name": s }), &["name"]),
        function("recall", "Retrieve archived observations (history keeps only [Memory #M] digests): id for the full tree, or query to search text", json!({ "id": int, "query": s }), &[]),
        function("ask_user", "Ask the user when key information is missing (recipient, password, verification code)", json!({ "question": s }), &["question"]),
        function("task_done", "Call when the task is done or impossible; give a short English summary", json!({ "summary": s, "success": b }), &["summary", "success"]),
    ];
    if batch {
        let mut step = serde_json::Map::new();
        for f in t.iter().filter(|f| nimbus_core::stream::STEP_TOOLS.iter().any(|n| f["function"]["name"] == *n)) {
            if let Some(p) = f["function"]["parameters"]["properties"].as_object() {
                step.extend(p.clone());
            }
        }
        step.insert("do".into(), json!({ "type": "string", "enum": nimbus_core::stream::STEP_TOOLS }));
        t.insert(0, function("act", "Preferred for 2 or more actions: do them in one call, in order. Each step runs the moment you finish writing it. Every step is {\"do\": <action>, ...that action's own parameters}. Stop the list before anything that depends on seeing the result.", json!({ "steps": { "type": "array", "items": { "type": "object", "properties": step, "required": ["do"] } } }), &["steps"]));
    }
    if subagents {
        t.push(function("delegate", "Run 2-4 independent text-only subtasks (drafting, translating, summarizing, analyzing text you provide) on parallel sub-agents and get all results at once. They cannot see the screen or act. Do not use it for a single short answer.", json!({ "tasks": { "type": "array", "items": s, "description": "1-4 self-contained subtasks" }, "context": { "type": "string", "description": "Text all subtasks need, e.g. copied source material" } }), &["tasks"]));
    }
    if omni {
        t.push(function("omni_execute", "Delegate a short, low-risk mechanical GUI sequence to the fast Omni model, which watches the live screen and acts (click, type, keys, scroll, wait). Verify the result afterwards.", json!({ "goal": { "type": "string", "description": "Precise goal, including exact text to type" }, "success_criteria": s, "max_steps": { "type": "integer", "description": "1-8, default 5" }, "sensitive": { "type": "boolean", "description": "true if the goal is irreversible" } }), &["goal", "success_criteria"]));
    }
    t
}

pub fn label(desk: &Desk, name: &str, a: &Value) -> String {
    let s = |k: &str| a[k].as_str().unwrap_or("");
    let target = if let Some(id) = a["element"].as_u64().filter(|&i| i > 0) {
        desk.tree.get(id as u32).filter(|n| !n.el.name.is_empty()).map_or(format!("element #{id}"), |n| format!("'{}'", cut(&n.el.name, 60)))
    } else if !s("target").is_empty() {
        format!("'{}' ({}, {})", cut(s("target"), 40), a["x"], a["y"])
    } else if a["x"].is_number() {
        format!("({}, {})", a["x"], a["y"])
    } else {
        String::new()
    };
    let mods = a["modifiers"].as_array().map(|m| m.iter().filter_map(Value::as_str).map(|m| format!("{m}+")).collect::<String>()).unwrap_or_default();
    match name {
        "omni_execute" => format!("Omni: {}", cut(s("goal"), 80)),
        "observe" => "Observe screen".into(),
        "delegate" => format!("Run {} sub-agent(s) in parallel", a["tasks"].as_array().map_or(0, Vec::len)),
        "zoom" => format!("Zoom ({}, {}) - ({}, {})", a["x1"], a["y1"], a["x2"], a["y2"]),
        "click" => {
            let verb = if s("button") == "right" { "Right-click" } else if a["count"].as_i64().unwrap_or(1) >= 2 { "Double-click" } else { "Click" };
            format!("{mods}{verb} {target}")
        }
        "hover" => format!("Hover {target}"),
        "type_text" => format!("Type \"{}\" {target}", cut(s("text"), 40)),
        "press_keys" => format!("Press {}", a["keys"].as_array().map(|k| k.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default()),
        "scroll" => format!("Scroll {}", s("direction")),
        "drag" => "Drag".into(),
        "open_app" => format!("Open {}", s("target")),
        "list_windows" => "List windows".into(),
        "focus_window" => format!("Focus '{}'", s("title")),
        "run_powershell" => format!("PowerShell: {}", cut(s("command"), 120)),
        "wait" => format!("Wait {} ms", a["ms"]),
        "watch" => format!("Watch {} s", a["seconds"]),
        "wait_for" => format!("Wait for '{}'", s("text")),
        "load_skill" => format!("Load skill {}", s("name")),
        "recall" => "Recall memory".into(),
        _ => name.into(),
    }
}

pub struct Desk {
    pub ui: Ui,
    pub tree: Tree,
    /// 模型当前看到的那张原始截图
    pub seen: Option<Frame>,
    zoom_region: Option<Rect>,
    /// (说明, 图)
    pub zoom_image: Option<(String, String)>,
    pub watch_frames: Vec<String>,
    pub target: isize,
    pub last_cursor: Option<Point>,
    pub press_check: Option<(Point, Frame)>,
    /// 复核刚抓到的整屏：紧接着的点击直接拿它当“点击前画面”，不必再抓一次。
    fresh: Option<(Instant, Frame)>,
    /// 本次点击需要用点击前画面做稳定判定基线。
    settle_from_press: bool,
    /// 这个时刻之后用户亲手操作过就视为接管；u64::MAX 表示关闭
    pub since: u64,
    presses: Vec<Point>,
    baseline: Option<Frame>,
    pub settled: bool,
    stop: Arc<dyn Fn() -> bool + Send + Sync>,
    /// 供精确定位复核使用
    refine_log: Arc<Mutex<Vec<String>>>,
}

pub fn is_own(w: &win::Window) -> bool {
    (w.title == "Nimbus" || w.title.starts_with("Nimbus ")) && matches!(win::process_name(w.pid).to_lowercase().as_str(), "msedge" | "chrome" | "brave" | "")
}

pub fn own_window() -> Option<win::Window> {
    win::windows_list().into_iter().find(is_own)
}

pub fn set_window_state(mode: &str) {
    let Some(own) = own_window() else { return };
    let area = win::work_area();
    match mode {
        "minimize" => win::show(own.handle, SW_MINIMIZE),
        "zoom" => win::show(own.handle, if win::is_zoomed(own.handle) { SW_RESTORE } else { SW_MAXIMIZE }),
        "mini" => {
            win::show(own.handle, SW_RESTORE);
            let w = (area.w * 24 / 100).max(420);
            let h = (area.h * 52 / 100).max(480);
            win::place_window(own.handle, true, Rect::new(area.right() - w - 12, area.bottom() - h - 12, w, h), SWP_NOACTIVATE);
        }
        "restore" => {
            win::show(own.handle, SW_RESTORE);
            let w = (area.w * 82 / 100).min(1280);
            let h = (area.h * 86 / 100).min(880);
            win::place_window(own.handle, false, Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h), SWP_SHOWWINDOW);
            win::focus(own.handle);
        }
        _ => {}
    }
}

/// 光标或目标处是否被 Nimbus 悬浮窗遮挡。
fn hide_if_covering(p: Point) {
    if let Some(own) = own_window() && !own.minimized && own.rect.contains(p) {
        win::show(own.handle, SW_MINIMIZE);
        ms(250);
    }
}

pub fn send_combo(combo: &str, hold_ms: u64, stop: &dyn Fn() -> bool) -> R<()> {
    let codes = text::key_codes(combo)?;
    let mut down = 0;
    let mut result = Ok(());
    for &c in &codes {
        result = win::key(c, false, text::is_extended(c));
        if result.is_err() {
            break;
        }
        down += 1;
        ms(10);
    }
    let start = Instant::now();
    while result.is_ok() && start.elapsed() < Duration::from_millis(hold_ms.min(5000)) && !stop() {
        ms(30);
    }
    for &c in codes[..down].iter().rev() {
        let r = win::key(c, true, text::is_extended(c));
        result = result.and(r);
    }
    result
}

impl Desk {
    pub fn new(stop: Arc<dyn Fn() -> bool + Send + Sync>) -> Self {
        Desk { ui: Ui::new(), tree: Tree::default(), seen: None, zoom_region: None, zoom_image: None, watch_frames: vec![], target: 0, last_cursor: None, press_check: None, fresh: None, settle_from_press: false, since: crate::now_ms(), presses: vec![], baseline: None, settled: false, stop, refine_log: Default::default() }
    }

    pub fn target_window(&self) -> Option<win::Window> {
        let fg = win::foreground();
        if fg.handle != 0 && !is_own(&fg) && !fg.title.is_empty() {
            return Some(fg);
        }
        win::windows_list().into_iter().find(|w| !is_own(w) && !w.minimized)
    }

    pub fn read_tree(&mut self) -> String {
        match self.target_window() {
            Some(w) => {
                self.target = w.handle;
                self.tree = self.ui.read(&w, 200);
                self.tree.text.clone()
            }
            None => {
                self.tree = Tree::default();
                "(no visible target window; probably on the desktop)".into()
            }
        }
    }

    fn focus_target(&self) {
        let fg = win::foreground();
        if fg.handle != 0 && !is_own(&fg) {
            return;
        }
        if let Some(h) = Some(self.target).filter(|&h| h != 0).or_else(|| self.target_window().map(|w| w.handle)) {
            win::focus(h);
            ms(150);
        }
    }

    fn move_to(&mut self, p: Point, speed: &str, drag: bool) -> R<()> {
        let from = win::cursor();
        let d = (((p.x - from.x).pow(2) + (p.y - from.y).pow(2)) as f64).sqrt();
        let duration = if d < 2.0 {
            0
        } else {
            match speed {
                "turbo" => 0,
                "fast" => (40.0 + d * 0.06).min(130.0) as u64,
                "deliberate" => (220.0 + d * 0.35).min(900.0) as u64,
                _ => (90.0 + d * 0.15).min(360.0) as u64,
            }
        };
        let duration = if drag { duration.max(180) } else { duration };
        win::glide(p, duration, drag)?;
        self.last_cursor = Some(p);
        Ok(())
    }

    pub fn takeover(&self) -> bool {
        if crate::input_watch::acted_since(self.since, 0) && crate::input_watch::acted_since(self.since, own_window().map_or(0, |w| w.handle)) {
            return true;
        }
        self.last_cursor.is_some_and(|l| {
            let c = win::cursor();
            (c.x - l.x).abs() + (c.y - l.y).abs() > 90
        })
    }

    /// 用户按着的修饰键会把点击变成别的操作。
    fn wait_modifiers(&self) -> R<bool> {
        let start = Instant::now();
        while [0x10, 0x11, 0x12, 0x5B].iter().any(|&k| win::key_down(k)) {
            if start.elapsed() > Duration::from_millis(1500) {
                return Err("A modifier key is being held on the keyboard; release it and retry".into());
            }
            ms(20);
        }
        Ok(start.elapsed() > Duration::from_millis(100))
    }

    fn press(&mut self, p: Point, button: &str, count: i64, speed: &str) -> R<()> {
        self.move_to(p, speed, false)?;
        // 让悬停状态与命中测试就绪
        ms(if speed == "turbo" { 12 } else { 24 });
        let now = win::cursor();
        if now != p {
            win::place_cursor(p)?;
        }
        let (down, up) = match button {
            "right" => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        };
        let (hold, gap) = match speed {
            "turbo" => (12, 30),
            "fast" => (18, 45),
            _ => (25, 60),
        };
        // 连击间隔必须小于系统双击时间
        let gap = gap.min(win::double_click_ms() / 3);
        for i in 0..count.clamp(1, 3) {
            if i > 0 {
                ms(gap);
            }
            win::mouse(down, 0)?;
            ms(hold);
            win::mouse(up, 0)?;
        }
        // 抬键后的等待由调用方负责（左键的焦点检查本身就要等 40 ms，不再叠加）
        Ok(())
    }

    /// 只在模型坐标不落在任何控件上（自绘界面、画布、游戏）时，裁出局部放大让模型二次指认。
    fn refine(&self, c: &Config, p: Point, target: &str) -> Option<Point> {
        let screen = win::screen();
        let k = (screen.h / 1080).max(1);
        let crop = Rect::new(p.x - 160 * k, p.y - 100 * k, 320 * k, 200 * k).intersect(&screen);
        let raw = win::capture(crop).ok()?;
        let big = crate::win::Frame { w: 960, h: 960 * raw.h / raw.w, bgra: nimbus_core::image::resize(&raw.bgra, raw.w as usize, raw.h as usize, 960, (960 * raw.h / raw.w) as usize).into() };
        let image = vision::jpeg(&big, 92).ok()?;
        let messages = vec![json!({ "role": "user", "content": [
            { "type": "text", "text": format!("This is an enlarged crop of a screen. Locate the click target: \"{target}\". Reply with JSON only: {{\"found\":true,\"x\":<0-1000>,\"y\":<0-1000>}} giving the exact centre of the target inside this crop, or {{\"found\":false}} if it is not visible.") },
            { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{image}") } }
        ] })];
        let stop = self.stop.clone();
        let (reply, _) = crate::model::complete(c, messages, 128, &move || stop(), Duration::from_secs(8)).ok()?;
        let v: Value = serde_json::from_str(&reply[reply.find('{')?..=reply.rfind('}')?]).ok()?;
        if v["found"] != true {
            return None;
        }
        let q = zoom_to_px(crop, v["x"].as_f64()?, v["y"].as_f64()?);
        self.refine_log.lock().unwrap().push(format!("refined ({},{}) -> ({},{})", p.x, p.y, q.x, q.y));
        Some(q)
    }

    /// 点击前复核。返回跟随后的位置与提示。
    fn verify(&mut self, p: Point) -> R<(Point, String)> {
        let Some(seen) = &self.seen else { return Ok((p, String::new())) };
        // 确认卡片等自身窗口盖住目标时先收起，否则复核会误判画面变了
        hide_if_covering(p);
        let screen = win::screen();
        let now = vision::grab()?;
        let at = Point { x: p.x - screen.x, y: p.y - screen.y };
        let taken = Instant::now();
        let radius = 260 * (screen.h / 1080).max(1);
        // 分辨率中途变了就是“内容换了”
        let verdict = if (seen.w, seen.h) == (now.w, now.h) { patch::check_bgra((now.w, now.h), &seen.bgra, &now.bgra, at, radius) } else { Verdict::Changed };
        match verdict {
            Verdict::Same => {
                self.fresh = Some((taken, now));
                Ok((p, String::new()))
            }
            Verdict::Moved { dx, dy } => {
                self.fresh = Some((taken, now));
                Ok((Point { x: p.x + dx, y: p.y + dy }, format!(" (target had moved by {dx},{dy} px; followed it)")))
            }
            Verdict::Changed => {
                // 目标区域本身一直在动（视频、游戏）时，再截一张也一样，照原样点
                ms(120);
                let later = vision::grab()?;
                if (later.w, later.h) != (now.w, now.h) || patch::check_bgra((now.w, now.h), &now.bgra, &later.bgra, at, 0) != Verdict::Same {
                    return Ok((p, " (area is animating)".into()));
                }
                Err("Not clicked: the screen around the target changed since your screenshot. Use the new observation".into())
            }
        }
    }

    /// 由工具参数得到最终落点。返回 (点, 提示)。
    fn aim(&mut self, c: &Config, a: &Value, check: bool) -> R<(Point, String)> {
        let screen = win::screen();
        if let Some(id) = a["element"].as_u64().filter(|&i| i > 0) {
            let node = self.tree.get(id as u32).ok_or(format!("Element {id} is stale; observe first"))?;
            let (p, note, live) = self.ui.live_point(node)?;
            // 控件改了名、读不到实时位置或来自 Win32 枚举：旧坐标要过画面复核才能点
            if live || !check {
                return Ok((p, note));
            }
            let (p, moved) = self.verify(p)?;
            return Ok((p, note + &moved));
        }
        // 刚回答完确认卡片时焦点在 Nimbus 上：先还给目标窗口
        if is_own(&win::foreground()) {
            self.focus_target();
        }
        let number = |k: &str| a[k].as_f64().or_else(|| a[k].as_str()?.parse().ok());
        let (Some(x), Some(y)) = (number("x"), number("y")) else { return Err("element or x,y required".into()) };
        if ![x, y].iter().all(|v| v.is_finite() && (-5.0..=1005.0).contains(v)) {
            return Err(format!("Coordinates ({x}, {y}) are outside 0-1000; give normalized 0-1000 values, not pixels"));
        }
        let zoomed = a["view"] == "zoom";
        let p = if zoomed { zoom_to_px(self.zoom_region.ok_or("No zoomed image yet; call zoom first")?, x, y) } else { norm_to_px(screen, x, y) };
        let precision = c.string("precision", "auto");
        let target = a["target"].as_str().unwrap_or("");
        let right = a["button"].as_str().unwrap_or("left") != "left";
        let same_window = self.target != 0 && win::foreground().handle == self.target;
        if precision != "off" && same_window {
            let mut elements = self.tree.elements();
            // 列表被截断时，直接问系统坐标处是什么
            if let Some(mut under) = self.ui.element_at(p) && !elements.iter().any(|e| e.rect == under.rect) {
                under.id = 100_000;
                elements.push(under);
            }
            // 右键与放大图坐标：只做语义匹配和贴边修正，不做邻近吸附
            let r = resolve(p, Some(target), &elements, screen.h);
            let usable = !(r.how == How::Snapped && (right || zoomed));
            if usable && let Some(id) = r.element {
                if let Some(node) = self.tree.get(id) && r.how != How::Inside {
                    let (live, note, fresh) = self.ui.live_point(node)?;
                    if !fresh && check {
                        return self.verify(r.point);
                    }
                    let point = if node.el.rect.contains(r.point) && node.el.rect.w > 240 { r.point } else { live };
                    let tag = if r.how == How::Semantic { format!(" (locked onto '{}')", cut(&node.el.name, 40)) } else { String::new() };
                    return Ok((point, format!("{note}{tag}")));
                }
                return if check { self.verify(r.point) } else { Ok((r.point, String::new())) };
            }
            if (r.element.is_none() || precision == "max") && !target.is_empty() && !zoomed && let Some(q) = self.refine(c, p, target) {
                return if check { self.verify(q) } else { Ok((q, String::new())) };
            }
        }
        if check { self.verify(p) } else { Ok((p, String::new())) }
    }

    fn focus_note(&self, under: isize, repair: bool) -> String {
        ms(40);
        if under == 0 {
            return String::new();
        }
        let fg = win::foreground();
        if fg.handle == under || fg.handle == 0 {
            return String::new();
        }
        let want = win::describe(win::hwnd(under));
        // 弹出菜单、同进程子窗口属于正常现象
        if fg.pid == want.pid || want.title.is_empty() {
            return String::new();
        }
        if repair && win::focus(under) {
            ms(80);
            return String::new();
        }
        format!(" (note: keyboard focus is now on '{}', not the clicked window '{}')", fg.title, want.title)
    }

    fn click(&mut self, c: &Config, a: &Value) -> R<String> {
        let speed = c.speed();
        self.fresh = None;
        let settle = std::mem::take(&mut self.settle_from_press);
        let (p, mut note) = self.aim(c, a, true)?;
        hide_if_covering(p);
        let mut p = p;
        if self.wait_modifiers()? {
            // 等按键松开期间画面可能已经变了：重新定位并复核
            (p, note) = self.aim(c, a, true)?;
            hide_if_covering(p);
        }
        let button = a["button"].as_str().unwrap_or("left").to_string();
        let count = a["count"].as_i64().unwrap_or(1);
        let under = win::root_window_at(p);
        // 复核帧还新鲜就直接用；元素编号点击、等过修饰键等情况照旧重新抓
        let before = match self.fresh.take() {
            Some((at, f)) if at.elapsed() < Duration::from_millis(60) => Some(f),
            _ => vision::grab().ok(),
        };
        if settle {
            self.baseline = before.as_ref().map(|f| vision::scaled(f, 480));
        }
        // 移动鼠标期间若别的程序弹窗盖住了目标（通知、置顶窗口），宁可不点
        self.move_to(p, &speed, false)?;
        let covering = win::root_window_at(p);
        if covering != under && covering != 0 && under != 0 && win::describe(win::hwnd(covering)).pid != win::describe(win::hwnd(under)).pid {
            return Err("Not clicked: another window appeared over the target while moving. Use the new observation".into());
        }
        with_modifiers(&a["modifiers"], || self.press(p, &button, count, &speed))?;
        if speed != "turbo" {
            win::pulse(p);
        }
        if button == "left" {
            note += &self.focus_note(under, false);
        } else {
            ms(40);
        }
        self.presses.push(p);
        if self.presses.len() > 24 {
            self.presses.remove(0);
        }
        let times = self.presses.iter().filter(|q| (q.x - p.x).abs() <= 6 && (q.y - p.y).abs() <= 6).count();
        if times > 1 {
            note += &format!(" (pressed at this place {times} times)");
        }
        self.press_check = before.map(|f| (p, f));
        Ok(format!("Clicked at ({},{}) px{note}", p.x, p.y))
    }

    /// 观察时判断上一次点击有没有反应；没有就附上该处放大图。
    pub fn reaction(&mut self) -> Option<String> {
        let (p, before) = self.press_check.take()?;
        let screen = win::screen();
        let at = Point { x: p.x - screen.x, y: p.y - screen.y };
        let responded = |now: &Frame| (now.w, now.h) != (before.w, before.h) || patch::reacted_bgra((now.w, now.h), &before.bgra, &now.bgra, at) || nimbus_core::image::change_ratio(&before.bgra, &now.bgra, 24) > 0.01;
        // 本步截图里已经看到反应就不用再抓；没看到时照旧抓最新画面确认（慢程序可能刚刚才响应）
        if self.seen.as_ref().is_some_and(|f| f.w == before.w && f.h == before.h && responded(f)) || responded(&vision::grab().ok()?) {
            return None;
        }
        let (nx, ny) = nimbus_core::geom::px_to_norm(screen, p);
        if self.zoom_image.is_none() && let Ok((image, region)) = vision::zoom(nx - 50.0, ny - 50.0, nx + 50.0, ny + 50.0) {
            self.zoom_region = Some(region);
            self.zoom_image = Some(("Enlarged area around the last click (no visible reaction there); click inside it with view=zoom".into(), image));
        }
        Some(format!("\n[Local check] Nothing visibly changed near the last click at ({nx},{ny}); it may have missed or the control is disabled."))
    }

    /// 记录动作前画面，稳定判定可在“变化后静止”时提前结束。
    pub fn set_baseline(&mut self, on: bool) {
        self.baseline = if on { vision::small_frame() } else { None };
    }

    /// 动作前调用。点击的基线推迟到按下前那一帧（同一画面，少抓一次整屏）。
    pub fn arm_baseline(&mut self, name: &str, a: &Value, c: &Config) {
        if !matches!(name, "click" | "type_text" | "press_keys" | "scroll" | "drag" | "focus_window") {
            return;
        }
        let submits = a["press_enter"] == true || ["enter", "return", "f5"].iter().any(|k| a["keys"].to_string().to_lowercase().contains(k));
        let on = c.flag("fastSettle") && !submits;
        self.settle_from_press = on && name == "click";
        self.set_baseline(on && name != "click");
    }

    pub fn wait_settled(&mut self, speed: &str) {
        let (min, max, quiet) = match speed {
            "turbo" => (60, 900, 40),
            "fast" => (120, 1600, 70),
            "deliberate" => (500, 3500, 180),
            _ => (210, 2500, 110),
        };
        let start = Instant::now();
        let baseline = self.baseline.take();
        let mut previous = vision::small_frame();
        self.settled = false;
        let mut changed = false;
        ms(quiet.min(min));
        while start.elapsed() < Duration::from_millis(max) && !(self.stop)() {
            let current = vision::small_frame();
            let (Some(p), Some(n)) = (&previous, &current) else {
                ms(min);
                return;
            };
            let still = nimbus_core::image::change_ratio(&p.bgra, &n.bgra, 24) < 0.001;
            if let Some(b) = &baseline {
                changed |= nimbus_core::image::change_ratio(&b.bgra, &n.bgra, 24) > 0.01;
            }
            let elapsed = start.elapsed().as_millis() as u64;
            if still && (elapsed >= min || (changed && elapsed >= min / 2)) {
                self.settled = true;
                return;
            }
            previous = current;
            ms(quiet);
        }
    }

    pub fn invoke(&mut self, name: &str, a: &Value, c: &Config) -> R<String> {
        let speed = c.speed();
        let stop = self.stop.clone();
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        match name {
            "observe" => Ok("Re-observed".into()),
            "act" => Err(format!("act needs a \"steps\" array; each step is {{\"do\": one of {}}}", nimbus_core::stream::STEP_TOOLS.join(", "))),
            "zoom" => {
                if !c.flag("vision") {
                    return Err("Screenshots are disabled; cannot zoom".into());
                }
                let n = |k: &str| a[k].as_f64().filter(|v| (-5.0..=1005.0).contains(v)).ok_or(format!("{k} must be a 0-1000 coordinate"));
                let (image, region) = vision::zoom(n("x1")?, n("y1")?, n("x2")?, n("y2")?)?;
                self.zoom_region = Some(region);
                self.zoom_image = Some((format!("Zoom region ({},{})-({},{}); ruler = full-screen coordinates, or click with view=zoom", a["x1"], a["y1"], a["x2"], a["y2"]), image));
                Ok("Zoomed; see image below".into())
            }
            "click" => self.click(c, a),
            "hover" => {
                let (p, note) = self.aim(c, a, true)?;
                hide_if_covering(p);
                self.move_to(p, &speed, false)?;
                ms(a["ms"].as_u64().unwrap_or(600).clamp(100, 5000));
                Ok(format!("Hovered{note}"))
            }
            "type_text" => {
                let mut note = String::new();
                let has_element = a["element"].as_u64().is_some_and(|i| i > 0);
                let (hx, hy) = (!a["x"].is_null(), !a["y"].is_null());
                if !has_element && hx != hy {
                    return Err("type_text needs both x and y (or an element number); only one coordinate was given".into());
                }
                if has_element || (hx && hy) {
                    let (p, n) = self.aim(c, a, true)?;
                    hide_if_covering(p);
                    self.wait_modifiers()?;
                    let under = win::root_window_at(p);
                    self.press(p, "left", 1, &speed)?;
                    ms(match speed.as_str() { "turbo" => 40, "fast" => 90, _ => 150 });
                    note += &n;
                    note += &self.focus_note(under, true);
                } else {
                    self.focus_target();
                }
                if a["clear"] == true {
                    send_combo("ctrl+a", 0, &*stop)?;
                    send_combo("backspace", 0, &*stop)?;
                }
                note += &self.send_text(&s("text"), &speed)?;
                if a["press_enter"] == true {
                    ms(if speed == "turbo" { 30 } else { 80 });
                    send_combo("enter", 0, &*stop)?;
                }
                Ok(format!("Typed{note}"))
            }
            "press_keys" => {
                self.focus_target();
                let gap = match speed.as_str() { "turbo" => 50, "fast" => 90, _ => 140 };
                let keys: Vec<String> = a["keys"].as_array().map(|k| k.iter().filter_map(|v| v.as_str().map(String::from)).collect()).or_else(|| a["keys"].as_str().map(|k| vec![k.to_string()])).unwrap_or_default();
                if keys.is_empty() {
                    return Err("keys is empty".into());
                }
                for combo in text::join_combos(&keys) {
                    let mut hold = a["hold_ms"].as_u64().unwrap_or(0);
                    // 长按 Esc 会被当成用户按停止键
                    if combo.to_lowercase().split('+').any(|k| k.trim() == "esc" || k.trim() == "escape") {
                        hold = 0;
                    }
                    send_combo(&combo, hold, &*stop)?;
                    ms(gap);
                }
                Ok("Keys pressed".into())
            }
            "scroll" => {
                let p = if a["element"].as_u64().is_some_and(|i| i > 0) || !a["x"].is_null() { self.aim(c, a, false)?.0 } else { win::screen().center() };
                hide_if_covering(p);
                let amount = a["amount"].as_i64().unwrap_or(5).clamp(1, 30);
                let direction = s("direction");
                let flag = if matches!(direction.as_str(), "left" | "right") { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL };
                let delta = if matches!(direction.as_str(), "down" | "left") { -120 } else { 120 };
                self.move_to(p, if speed == "turbo" { "turbo" } else { "fast" }, false)?;
                ms(15);
                with_modifiers(&a["modifiers"], || {
                    for _ in 0..amount {
                        win::mouse(flag, delta)?;
                        ms(if speed == "turbo" { 8 } else { 18 });
                    }
                    Ok(())
                })?;
                Ok("Scrolled".into())
            }
            "drag" => {
                let end = |prefix: &str| json!({ "element": a[format!("{prefix}_element")], "x": a[format!("{prefix}_x")], "y": a[format!("{prefix}_y")] });
                let (from, _) = self.aim(c, &end("from"), true)?;
                let (to, _) = self.aim(c, &end("to"), false)?;
                hide_if_covering(from);
                self.wait_modifiers()?;
                with_modifiers(&a["modifiers"], || {
                    self.move_to(from, &speed, false)?;
                    ms(24);
                    win::mouse(MOUSEEVENTF_LEFTDOWN, 0)?;
                    ms(120);
                    // 无论成败都要松开按键
                    let moved = self.move_to(to, "deliberate", true);
                    ms(120);
                    let released = win::mouse(MOUSEEVENTF_LEFTUP, 0);
                    moved.and(released)
                })?;
                Ok("Dragged".into())
            }
            "open_app" => {
                let (target, args) = (s("target"), s("arguments"));
                let before = win::foreground().handle;
                open_app(&target, &args)?;
                let start = Instant::now();
                while start.elapsed() < Duration::from_millis(3000) && win::foreground().handle == before && !stop() {
                    ms(50);
                }
                self.target = 0;
                Ok(format!("Launched {target}"))
            }
            "list_windows" => Ok(win::windows_list().iter().filter(|w| !is_own(w)).map(|w| format!("- \"{}\" [{}]{}", w.title, win::process_name(w.pid), if w.minimized { " (minimized)" } else { "" })).collect::<Vec<_>>().join("\n")),
            "focus_window" => {
                let title = s("title").to_lowercase();
                let found = win::windows_list().into_iter().find(|w| !is_own(w) && !title.is_empty() && (w.title.to_lowercase().contains(&title) || win::process_name(w.pid).to_lowercase() == title));
                let w = found.ok_or(format!("No window title contains '{}'", s("title")))?;
                win::focus(w.handle);
                self.target = w.handle;
                Ok(format!("Focused window: {}", w.title))
            }
            "run_powershell" => powershell(&s("command"), Duration::from_secs(90), &*stop),
            "wait" => {
                let total = a["ms"].as_u64().unwrap_or(1000).clamp(100, 10_000);
                let start = Instant::now();
                // 画面变化过、之后连续静止 2.5 秒就提前结束
                let reference = if c.flag("smartWait") && total >= 3000 { vision::small_frame() } else { None };
                let mut last = reference.clone();
                let mut changed_at: Option<Instant> = None;
                while start.elapsed() < Duration::from_millis(total) && !stop() {
                    ms(100);
                    let (Some(r), Some(l)) = (&reference, &last) else { continue };
                    let Some(now) = vision::small_frame() else { continue };
                    if nimbus_core::image::change_ratio(&l.bgra, &now.bgra, 24) > 0.002 {
                        changed_at = Some(Instant::now());
                    }
                    let differs = nimbus_core::image::change_ratio(&r.bgra, &now.bgra, 24) > 0.01;
                    last = Some(now);
                    if differs && changed_at.is_some_and(|t| t.elapsed() > Duration::from_millis(2500)) {
                        return Ok(format!("Screen settled after {} ms", start.elapsed().as_millis()));
                    }
                }
                Ok(format!("Waited {} ms", start.elapsed().as_millis()))
            }
            "watch" => {
                let seconds = a["seconds"].as_u64().unwrap_or(3).clamp(1, 15);
                let start = Instant::now();
                let mut frames: Vec<String> = Vec::new();
                let mut previous: Option<Frame> = None;
                let mut changes = 0.0;
                let mut last_kept = Instant::now();
                while start.elapsed() < Duration::from_secs(seconds) && !stop() {
                    if let Some(now) = vision::small_frame() {
                        let diff = previous.as_ref().map_or(1.0, |p| nimbus_core::image::change_ratio(&p.bgra, &now.bgra, 24));
                        if previous.is_some() {
                            changes += diff;
                        }
                        if diff > 0.03 && (frames.is_empty() || last_kept.elapsed() > Duration::from_millis(seconds * 160)) {
                            if let Ok(f) = vision::grab() && let Ok(j) = vision::jpeg(&vision::scaled(&f, 1280), 75) {
                                frames.push(j);
                                last_kept = Instant::now();
                            }
                        }
                        previous = Some(now);
                    }
                    ms(250);
                }
                let excess = frames.len().saturating_sub(6);
                frames.drain(..excess);
                let n = frames.len();
                self.watch_frames = frames;
                Ok(format!("Watched {seconds} s; {n} key frame(s); cumulative change {:.0}%", changes * 100.0))
            }
            "wait_for" => {
                let needle = s("text").to_lowercase();
                if needle.is_empty() {
                    return Err("text is required".into());
                }
                let total = a["timeout_ms"].as_u64().unwrap_or(5000).clamp(500, 15_000);
                let start = Instant::now();
                loop {
                    if let Some(w) = self.target_window() && self.ui.read(&w, 400).nodes.iter().any(|n| n.el.name.to_lowercase().contains(&needle)) {
                        return Ok(format!("'{}' appeared after {} ms", s("text"), start.elapsed().as_millis()));
                    }
                    if start.elapsed() > Duration::from_millis(total) || stop() {
                        return Ok(format!("'{}' did not appear within {total} ms (the app may not expose it; check the screenshot)", s("text")));
                    }
                    ms(250);
                }
            }
            "load_skill" => {
                let wanted = s("name");
                crate::config::installed("skill").into_iter().find(|i| i.name == wanted).map(|i| format!("[Skill {}]\n{}", i.title, i.body)).ok_or(format!("No skill named '{wanted}'"))
            }
            _ => Err(format!("Unknown tool: {name}")),
        }
    }

    pub fn drain_refine_log(&self) -> Vec<String> {
        std::mem::take(&mut *self.refine_log.lock().unwrap())
    }

    /// 短文本走 Unicode 按键；长文本或含换行走剪贴板并恢复原内容。
    fn send_text(&mut self, value: &str, speed: &str) -> R<String> {
        let value = value.replace("\r\n", "\n");
        let stop = self.stop.clone();
        if value.chars().count() > 40 || value.contains(['\n', '\t']) {
            let backup = win::clipboard_save();
            win::clipboard_set_text(&value)?;
            ms(60);
            let sent = send_combo("ctrl+v", 0, &*stop);
            ms(if backup.is_empty() { 40 } else { 250 });
            let mut note = String::new();
            if !backup.is_empty() && let Err(e) = win::clipboard_restore(&backup) {
                note = format!(" (warning: the original clipboard could not be restored: {e})");
            }
            sent?;
            return Ok(note);
        }
        let units: Vec<u16> = value.encode_utf16().collect();
        let size = if speed == "deliberate" { 1 } else { 12 };
        let mut i = 0;
        while i < units.len() {
            if stop() {
                return Err("Stopped by user while typing".into());
            }
            let mut n = size.min(units.len() - i);
            // 不拆开代理对
            if (0xD800..0xDC00).contains(&units[i + n - 1]) && i + n < units.len() {
                n += 1;
            }
            win::type_unicode(&units[i..i + n])?;
            i += n;
            ms(match speed { "turbo" => 4, "deliberate" => 30, _ => 10 });
        }
        Ok(String::new())
    }
}

fn with_modifiers<T>(modifiers: &Value, action: impl FnOnce() -> R<T>) -> R<T> {
    let mut codes = Vec::new();
    for m in modifiers.as_array().into_iter().flatten().filter_map(Value::as_str) {
        let m = m.to_lowercase();
        if !["ctrl", "control", "shift", "alt", "win"].contains(&m.as_str()) {
            return Err(format!("modifiers supports ctrl, shift, alt, win only; got: {m}"));
        }
        codes.push(text::virtual_key(&m).unwrap());
    }
    let mut down = 0;
    let mut result = Ok(());
    for &c in &codes {
        result = win::key(c, false, c == 0x5B);
        if result.is_err() {
            break;
        }
        down += 1;
    }
    let out = result.and_then(|_| action());
    for &c in codes[..down].iter().rev() {
        let released = win::key(c, true, c == 0x5B);
        if out.is_ok() {
            released?;
        }
    }
    out
}

fn open_app(target: &str, args: &str) -> R<()> {
    if target.trim().is_empty() {
        return Err("target is required".into());
    }
    let first = win::shell_open(target, args);
    if first.is_ok() {
        return first;
    }
    let lower = target.to_lowercase();
    let relative = match lower.trim_end_matches(".exe") {
        "chrome" => Some(r"Google\Chrome\Application\chrome.exe"),
        "msedge" | "edge" => Some(r"Microsoft\Edge\Application\msedge.exe"),
        _ => None,
    };
    for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let (Some(rel), Ok(b)) = (relative, std::env::var(base)) {
            let path = format!(r"{b}\{rel}");
            if std::path::Path::new(&path).exists() && win::shell_open(&path, args).is_ok() {
                return Ok(());
            }
        }
    }
    first
}

pub fn format_shell(stdout: &str, stderr: &str, code: i32, truncated: bool) -> String {
    const LIMIT: usize = 8000;
    let tail = if code != 0 { format!("\n[exit code {code}] {}", cut(stderr.trim(), 3000)) } else { String::new() };
    let room = LIMIT.saturating_sub(tail.chars().count());
    let mut out: String = stdout.chars().take(room).collect();
    if stdout.chars().count() > room || truncated {
        out += "\n…(output truncated)";
    }
    out += &tail;
    if out.trim().is_empty() { "(command succeeded, no output)".into() } else { out.trim().into() }
}

pub fn powershell(command: &str, timeout: Duration, stop: &dyn Fn() -> bool) -> R<String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let wrapped = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; if ($PSStyle) {{ $PSStyle.OutputRendering='PlainText' }}; {command}");
    let encoded = B64.encode(wrapped.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>());
    let spawn = |exe: &str| Command::new(exe).args(["-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-EncodedCommand", &encoded]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000).spawn();
    let mut child = spawn("pwsh.exe").or_else(|_| spawn("powershell.exe")).map_err(|e| format!("Cannot start PowerShell: {e}"))?;
    let drain = |mut pipe: Box<dyn Read + Send>| {
        let data = Arc::new(Mutex::new((Vec::new(), false, false)));
        let shared = data.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let mut d = shared.lock().unwrap();
                        if d.0.len() < 40_000 { d.0.extend_from_slice(&buf[..n]) } else { d.1 = true }
                    }
                }
            }
            shared.lock().unwrap().2 = true;
        });
        data
    };
    let out = drain(Box::new(child.stdout.take().unwrap()));
    let err = drain(Box::new(child.stderr.take().unwrap()));
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let stopped = stop();
        if stopped || start.elapsed() > timeout {
            let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &child.id().to_string()]).creation_flags(0x0800_0000).output();
            let _ = child.kill();
            return Ok(if stopped { "Task stopped by user; command terminated".into() } else { format!("Command timed out ({} s) and was terminated", timeout.as_secs()) });
        }
        ms(50);
    };
    // 后台子进程可能一直握着管道：进程退出后最多再等 0.5 秒
    let end = Instant::now() + Duration::from_millis(500);
    while Instant::now() < end && !(out.lock().unwrap().2 && err.lock().unwrap().2) {
        ms(10);
    }
    let o = out.lock().unwrap();
    let e = err.lock().unwrap();
    Ok(format_shell(&String::from_utf8_lossy(&o.0), &String::from_utf8_lossy(&e.0), status.code().unwrap_or(-1), o.1))
}
