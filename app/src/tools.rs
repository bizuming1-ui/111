//! 工具定义与执行。点击流水线：语义锁定 → 实时位置/遮挡 → 放大复核 → 画面复核与跟随 → 像素校验 → 反应检测。
use nimbus_core::policy::Stagnant;
use crate::config::Config;
use crate::uia::{Tree, Ui};
use crate::vision;
use crate::win::{self, Frame, R};
#[cfg(windows)]
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use nimbus_core::geom::{Point, Rect, Separation, separate_click};
use nimbus_core::align::{self, Align};
use nimbus_core::motion;
use nimbus_core::space::Space;
use nimbus_core::patch::{self, Verdict};
use nimbus_core::target::{How, resolve};
use nimbus_core::text::{self, cut};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};
#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::*;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::*;
#[cfg(not(windows))]
use crate::win::{MOUSEEVENTF_HWHEEL, MOUSEEVENTF_WHEEL, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SWP_NOACTIVATE, SWP_SHOWWINDOW};
use nimbus_core::prompt::Os;

/// 连点快速通道里，复核提前多久开始。Linux 抓一小块加比较远不到 2 ms；Windows 的 DXGI 整帧增量拷贝留 4 ms。
const CHECK_LEAD: Duration = Duration::from_millis(if cfg!(windows) { 4 } else { 2 });

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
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
        "run_shell" => format!("Linux: {}", cut(s("command"), 120)),
        "wait" => format!("Wait {} ms", a["ms"]),
        "watch" => format!("Watch {} s", a["seconds"]),
        "wait_for" => format!("Wait for '{}'", s("text")),
        "load_skill" => format!("Load skill {}", s("name")),
        "recall" => "Recall memory".into(),
        "remember" => format!("Remember: {}", cut(s("text"), 60)),
        "annotate" => format!("Mark {} shape(s) on screen", a["shapes"].as_array().map_or(0, Vec::len)),
        _ => name.into(),
    }
}

/// 本程序控制的桌面种类（决定提示词与可用的命令工具）
pub fn os() -> Os {
    if cfg!(not(windows)) {
        return Os::Linux;
    }
    static WSL: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("SystemRoot").is_some_and(|r| std::path::Path::new(&r).join("System32\\wsl.exe").exists()));
    if *WSL { Os::WindowsWsl } else { Os::Windows }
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
    /// 连点批次最后一下的（位置, 按下前画面, 画面在屏幕上的区域）；`press_check` 仍是第一下，供点击前复核使用
    batch_last: Option<(Point, Frame, Rect)>,
    /// 复核刚抓到的整屏：紧接着的点击直接拿它当“点击前画面”，不必再抓一次。
    fresh: Option<(Instant, Frame)>,
    /// 本次点击需要用点击前画面做稳定判定基线。
    settle_from_press: bool,
    /// 这个时刻之后用户亲手操作过就视为接管；u64::MAX 表示关闭
    pub since: u64,
    presses: Vec<Point>,
    /// 上一次按下（时刻, 位置, 键）：用来避免两次单击被系统认成双击
    last_press: Option<(Instant, Point, String)>,
    baseline: Option<Frame>,
    pub settled: bool,
    /// 连点链：本批上一次点击所在的顶层窗口与按下时刻。非空时后续点击走快速通道。
    pub chain: Option<(isize, Instant)>,
    stop: Arc<dyn Fn() -> bool + Send + Sync>,
    /// 供精确定位复核使用
    refine_log: Arc<Mutex<Vec<String>>>,
    /// 点了没反应的位置
    stagnant: Stagnant,
}

pub fn is_own(w: &win::Window) -> bool {
    if w.title != "Nimbus" && !w.title.starts_with("Nimbus ") {
        return false;
    }
    let process = win::process_name(w.pid).to_lowercase();
    // Windows：面板进程名读不到时仍按标题认。Linux 上很多程序不报进程号（进程名为空），
    // 只有浏览器进程才算自己的面板，否则会把标题恰好以 Nimbus 开头的目标窗口挪走
    matches!(process.as_str(), "msedge" | "chrome" | "brave") || (cfg!(windows) && process.is_empty()) || (cfg!(not(windows)) && matches!(process.as_str(), "chromium" | "chromium-browse" | "firefox" | "firefox-esr" | "firefox-bin"))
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
            // 面板越小，挡住目标、干扰模型看图的机会越少
            let w = (area.w * 19 / 100).clamp(420, 520);
            let h = (area.h * 44 / 100).clamp(480, 640);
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
        Desk { ui: Ui::new(), tree: Tree::default(), seen: None, zoom_region: None, zoom_image: None, watch_frames: vec![], target: 0, last_cursor: None, press_check: None, batch_last: None, fresh: None, settle_from_press: false, since: crate::now_ms(), presses: vec![], last_press: None, baseline: None, settled: false, chain: None, stop, refine_log: Default::default(), stagnant: Default::default() }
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
        while win::modifiers_down() {
            if start.elapsed() > Duration::from_millis(1500) {
                return Err("A modifier key is being held on the keyboard; release it and retry".into());
            }
            ms(20);
        }
        Ok(start.elapsed() > Duration::from_millis(100))
    }

    /// 同一位置紧接着再点会变成双击。控件够大就错开几像素（仍在控件内，不耽误时间），否则等过双击时限。
    fn avoid_double_click(&self, p: Point, button: &str) -> Point {
        let Some((at, q, b)) = &self.last_press else { return p };
        let limit = Duration::from_millis(win::double_click_ms() + 30);
        if b != button || at.elapsed() >= limit {
            return p;
        }
        let elements = self.tree.elements();
        let control = elements.iter().filter(|e| e.rect.contains(p)).min_by_key(|e| e.rect.area()).map(|e| e.rect);
        match separate_click(p, *q, win::double_click_box(), control) {
            Separation::Clear => p,
            Separation::Shift(moved) if win::root_window_at(moved) == win::root_window_at(p) => moved,
            _ => {
                sleep(limit.saturating_sub(at.elapsed()));
                p
            }
        }
    }

    fn press(&mut self, p: Point, button: &str, count: i64, speed: &str) -> R<()> {
        let p = self.avoid_double_click(p, button);
        self.move_to(p, speed, false)?;
        // 让悬停状态与命中测试就绪
        ms(if speed == "turbo" { 12 } else { 24 });
        let now = win::cursor();
        if now != p {
            win::place_cursor(p)?;
        }
        let (down, up) = win::button_flags(button);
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
            self.last_press = Some((Instant::now(), p, button.to_string()));
            win::button_at(p, down)?;
            ms(hold);
            // 即使带坐标的抬起失败，也要让按键松开
            win::button_at(p, up).or_else(|_| win::mouse(up, 0))?;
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
            { "type": "text", "text": format!("This is an enlarged crop of a screen. Locate the click target: \"{target}\". Reply with JSON only: {{\"found\":true,\"x\":<0-1000>,\"y\":<0-1000>}} giving the exact centre of the target, normalized to 0-1000 over this image (top-left 0,0; bottom-right 1000,1000), or {{\"found\":false}} if it is not visible.") },
            { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{image}") } }
        ] })];
        let stop = self.stop.clone();
        let reply = crate::model::complete(c, messages, &move || stop(), Duration::from_secs(10)).ok()?;
        // 放大裁剪图内的 0-1000 坐标 → 屏幕像素
        let (x, y) = nimbus_core::lenient::located(&reply)?;
        let q = nimbus_core::geom::norm_to_px(crop, x, y);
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
                // 同一批里连点同一处：画面变化来自上一次点击本身；只要目标与那次按下前一致就照点
                if let Some((q, before)) = &self.press_check
                    && (p.x - q.x).abs() <= 6
                    && (p.y - q.y).abs() <= 6
                    && (before.w, before.h) == (now.w, now.h)
                    && patch::check_bgra((now.w, now.h), &before.bgra, &now.bgra, at, 0) == Verdict::Same
                {
                    return Ok((p, String::new()));
                }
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
    /// 点击目标的可见名称：模型给的、控件编号指向的、以及坐标落点处最小的控件（供安全审查）。
    pub fn target_label(&self, a: &Value) -> String {
        if let Some(n) = a["element"].as_u64().filter(|&i| i > 0).and_then(|i| self.tree.get(i as u32)) {
            return n.el.name.clone();
        }
        let said = a["target"].as_str().unwrap_or("");
        let under = match (a["x"].as_f64(), a["y"].as_f64()) {
            (Some(x), Some(y)) if a["view"] != "zoom" || self.zoom_region.is_some() => {
                // 放大图内的坐标也要读到真实控件名，否则“删除 / 支付”检查会被绕过
                let p = match self.zoom_region.filter(|_| a["view"] == "zoom") {
                    Some(region) => win::space().zoom_point(win::screen(), region, x, y),
                    None => win::space().to_screen(win::screen(), x, y),
                };
                let hits = self.tree.elements().into_iter().filter(|e| e.rect.contains(p) && !e.name.is_empty());
                // Linux 的文字行来自 OCR，同一处可能有多条（含乱码）：任何一条像危险按钮都算
                if cfg!(windows) {
                    hits.min_by_key(|e| e.rect.w as i64 * e.rect.h as i64).map(|e| e.name)
                } else {
                    let mut hits: Vec<_> = hits.collect();
                    hits.sort_by_key(|e| (!nimbus_core::safety::irreversible_label(&e.name), e.rect.area()));
                    hits.into_iter().next().map(|e| e.name)
                }
            }
            _ => None,
        };
        // 任何一个名称看起来不可逆都要确认
        match under {
            Some(u) if nimbus_core::safety::irreversible_label(&u) => u,
            _ => said.into(),
        }
    }

    /// 最近一次点击位置（截图上画红十字）
    pub fn last_click(&self) -> Option<Point> {
        self.presses.last().copied()
    }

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
        let space = win::space();
        let zoomed = a["view"] == "zoom";
        // 放大图里的像素坐标可能大于屏幕尺寸，范围检查只针对全屏坐标
        if !(zoomed && space == Space::Pixel) && !space.in_range(screen, x, y) {
            return Err(space.range_error(screen, x, y));
        }
        let p = if zoomed { space.zoom_point(screen, self.zoom_region.ok_or("No zoomed image yet; call zoom first")?, x, y) } else { space.to_screen(screen, x, y) };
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
                    // 宽控件保留模型指的位置，但要跟着控件的实时位移走：列表滚动后缓存坐标已经不是它了
                    let moved = |now: Rect| Some(Point { x: r.point.x + now.x - node.el.rect.x, y: r.point.y + now.y - node.el.rect.y }).filter(|&q| now.contains(q));
                    let wide = node.el.rect.contains(r.point) && node.el.rect.w > 240;
                    let point = if wide { self.ui.live_rect(node).and_then(moved).unwrap_or(live) } else { live };
                    let tag = if r.how == How::Semantic { format!(" (locked onto '{}')", cut(&node.el.name, 40)) } else { String::new() };
                    return Ok((point, format!("{note}{tag}")));
                }
                return if check { self.verify(r.point) } else { Ok((r.point, String::new())) };
            }
            // 控件树对不上时先用本地 OCR 按标签校准（不联网）；确认或纠正成功就省掉一次模型二次指认
            if r.element.is_none() && precision == "auto" && !target.is_empty() && !zoomed && !right && c.flag("localOcr") {
                let around = Rect::new(p.x - screen.w / 8, p.y - screen.h / 8, screen.w / 4, screen.h / 4).intersect(&screen);
                match crate::ocr::read(around).map(|lines| align::align(p, target, &lines, screen)) {
                    Some(Align::Confirmed) => return if check { self.verify(p) } else { Ok((p, String::new())) },
                    Some(Align::Corrected(q)) => {
                        self.refine_log.lock().unwrap().push(format!("OCR '{}' ({},{}) -> ({},{})", cut(target, 40), p.x, p.y, q.x, q.y));
                        return if check { self.verify(q) } else { Ok((q, String::new())) };
                    }
                    _ => {}
                }
            }
            if nimbus_core::policy::should_refine(&precision, r.element.is_some(), self.stagnant.any()) && !target.is_empty() && !zoomed && let Some(q) = self.refine(c, p, target) {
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

    /// 连点快速通道：控件吸附 + 窗口检查 + 按下/抬起，两次按下之间为设定的 12–30 ms。
    /// 返回 `None` 表示条件不满足，走完整的精度流水线（含画面复核）。
    fn burst_click(&mut self, c: &Config, a: &Value) -> R<Option<String>> {
        let Some((window, last)) = self.chain else { return Ok(None) };
        if !c.flag("batch")
            // 隔得久了就不算连点：重新走完整复核
            || last.elapsed() > Duration::from_secs(1)
            || c.string("precision", "auto") == "max"
            || a["count"].as_i64().unwrap_or(1) != 1
            || a["view"] == "zoom"
            || a["sensitive"] == true
            || a["modifiers"].as_array().is_some_and(|m| !m.is_empty())
        {
            return Ok(None);
        }
        let screen = win::screen();
        let button = a["button"].as_str().unwrap_or("left").to_string();
        let p = if let Some(id) = a["element"].as_u64().filter(|&i| i > 0) {
            let Some(node) = self.tree.get(id as u32) else { return Ok(None) };
            let (p, _, live) = self.ui.live_point(node)?;
            if !live {
                return Ok(None);
            }
            p
        } else {
            let (Some(x), Some(y)) = (a["x"].as_f64(), a["y"].as_f64()) else { return Ok(None) };
            if !win::space().in_range(screen, x, y) {
                return Ok(None);
            }
            let p = win::space().to_screen(screen, x, y);
            // 控件树只属于读取它的那个窗口。连点落在弹出菜单等另一个顶层窗口上时，
            // 用它吸附会把落点挪到底下被盖住的控件坐标上，点错菜单项
            if self.tree.window == window {
                let r = resolve(p, a["target"].as_str(), &self.tree.elements(), screen.h);
                if r.element.is_some() && !(r.how == How::Snapped && button != "left") { r.point } else { p }
            } else {
                p
            }
        };
        // 同一处的重复点击不做画面比对：那里的变化来自上一下点击本身
        let repeat = self.last_press.as_ref().is_some_and(|l| (p.x - l.1.x).abs() <= 6 && (p.y - l.1.y).abs() <= 6);
        // 可能要等过双击时限（最长约 0.4 秒）：先等完，复核才不会过期
        let p = self.avoid_double_click(p, &button);
        let interval = Duration::from_millis(nimbus_core::qwen::click_interval(c.int("clickIntervalMs", 18)));
        // 先睡掉间隔的大部分，复核紧贴着按下做：旧版先复核再睡十几毫秒，期间弹出的东西看不见
        let wait = interval.saturating_sub(last.elapsed() + CHECK_LEAD);
        // 等待间隔的同时让光标连续飞向目标（停在复核区域之外），不够的时间最多补 24 ms
        let flying = Instant::now();
        if c.flag("fluidCursor") && !repeat {
            let at = Point { x: p.x - screen.x, y: p.y - screen.y };
            let area = patch::reaction_area(at, screen.w, screen.h);
            self.fly(p, Rect::new(screen.x + area.x, screen.y + area.y, area.w, area.h), wait)?;
        }
        sleep(wait.saturating_sub(flying.elapsed()));
        // 上一次点击弹出或切换了窗口：退回完整流水线，由画面复核决定能不能点
        if win::root_window_at(p) != window || self.wait_modifiers()? {
            return Ok(None);
        }
        // 目标周围必须仍是模型看到的样子（只抓、只比一小块，与间隔等待重叠）
        let mut before = None;
        if !repeat && let Some(seen) = &self.seen {
            if (seen.w, seen.h) != (screen.w, screen.h) {
                return Ok(None);
            }
            let at = Point { x: p.x - screen.x, y: p.y - screen.y };
            let (now, area) = vision::grab_around(patch::reaction_area(at, screen.w, screen.h))?;
            if patch::check_patch((seen.w, seen.h), &seen.bgra, &now.bgra, area, at) != Verdict::Same {
                return Ok(None);
            }
            before = Some((now, area));
        }
        sleep(interval.saturating_sub(last.elapsed()));
        if (self.stop)() {
            return Err("Stopped by user".into());
        }
        let (down, up) = win::button_flags(&button);
        // 先把光标精确放到位并核实（悬停状态就绪），再按下
        win::place_cursor(p)?;
        let at = Instant::now();
        win::button_at(p, down)?;
        ms(6);
        win::button_at(p, up).or_else(|_| win::mouse(up, 0))?;
        self.last_press = Some((at, p, button));
        self.last_cursor = Some(p);
        self.chain = Some((window, at));
        // “点了有没有反应”跟着本批最后一次点击看。旧版一直盯着第一下：按键盘/计算器时第一个键的
        // 高亮消失后被误判为没反应，下一步被强制深度思考、下一次点击还会被拒绝
        if let Some((frame, area)) = before {
            self.batch_last = Some((p, frame, area));
        }
        self.presses.push(p);
        if self.presses.len() > 24 {
            self.presses.remove(0);
        }
        Ok(Some(format!("Clicked at ({},{}) px (+{} ms)", p.x, p.y, last.elapsed().as_millis())))
    }

    /// 连点途中的光标飞行。用户在这期间动了鼠标就立即放手。
    fn fly(&mut self, target: Point, keep_out: Rect, window: Duration) -> R<()> {
        let from = win::cursor();
        // 光标不在本程序上次放下的位置：用户正在用鼠标，不接手
        if self.last_cursor != Some(from) {
            return Ok(());
        }
        let Some(end) = motion::approach(from, target, keep_out) else { return Ok(()) };
        let total = window.max(Duration::from_millis(motion::flight_ms(from, end)));
        let start = Instant::now();
        let mut expected = from;
        loop {
            let t = start.elapsed().as_secs_f64() / total.as_secs_f64();
            if win::cursor() != expected || (self.stop)() {
                return Ok(());
            }
            expected = motion::at(from, end, t);
            // 同步定位（SetCursorPos 并核实）：SendInput 是异步的，紧接着读光标可能还是旧值
            win::place_cursor(expected)?;
            self.last_cursor = Some(expected);
            if t >= 1.0 {
                return Ok(());
            }
            ms(2);
        }
    }

    fn click(&mut self, c: &Config, a: &Value) -> R<String> {
        if let Some(done) = self.burst_click(c, a)? {
            return Ok(done);
        }
        self.chain = None;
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
        if count == 1 && button == "left" && self.stagnant.intercept(p.x, p.y) {
            return Err("Not clicked: the last click at this exact spot had no visible reaction. Zoom in, aim at the real control or use the keyboard; repeating it once more will be allowed".into());
        }
        let under = win::root_window_at(p);
        if win::blocks_input(under) {
            return Err(format!("Not clicked: '{}' runs as administrator and Windows discards input from a normal process. Ask the user to start Nimbus as administrator", win::describe(win::hwnd(under)).title));
        }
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
        self.batch_last = None;
        self.chain = self.last_press.as_ref().map(|l| (under, l.0));
        Ok(format!("Clicked at ({},{}) px{note}", p.x, p.y))
    }

    /// 观察时判断上一次点击有没有反应；没有就附上该处放大图。
    pub fn reaction(&mut self) -> Option<String> {
        let last = self.batch_last.take();
        let first = self.press_check.take()?;
        // 连点批次：局部看最后一下，整屏再与第一下之前比较
        let (first_at, full) = first;
        let p = last.as_ref().map_or(first_at, |l| l.0);
        let screen = win::screen();
        let at = Point { x: p.x - screen.x, y: p.y - screen.y };
        let responded = |now: &Frame| {
            (now.w, now.h) != (full.w, full.h)
                || match &last {
                    // 最后一下只保留了目标周围；任何位置有变化（如计算器显示屏，远离按键且不到 1%）都说明点击生效了
                    Some((_, before, area)) => patch::reacted_patch((now.w, now.h), &before.bgra, *area, &now.bgra, at) || nimbus_core::image::change_ratio(&full.bgra, &now.bgra, 24) > 0.0005,
                    None => patch::reacted_bgra((now.w, now.h), &full.bgra, &now.bgra, at) || nimbus_core::image::change_ratio(&full.bgra, &now.bgra, 24) > 0.01,
                }
        };
        // 本步截图里已经看到反应就不用再抓；没看到时照旧抓最新画面确认（慢程序可能刚刚才响应）
        if self.seen.as_ref().is_some_and(|f| f.w == full.w && f.h == full.h && responded(f)) || responded(&vision::grab().ok()?) {
            self.stagnant.clear();
            return None;
        }
        self.stagnant.dead(p.x, p.y);
        let space = win::space();
        let (nx, ny) = space.from_screen(screen, p);
        // 点击处周围约 1/10 屏幕
        let (rx, ry) = match space {
            Space::Pixel => (screen.w as f64 / 20.0, screen.h as f64 / 20.0),
            Space::Norm => (50.0, 50.0),
        };
        if self.zoom_image.is_none() && let Ok((image, region)) = vision::zoom(nx - rx, ny - ry, nx + rx, ny + ry) {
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
        let mut last_change = Instant::now();
        self.settled = false;
        let mut changed = false;
        // 视频、转圈这类停不下来的画面：忽略动画区域后静止即可，不必等满上限
        let mut still = nimbus_core::stillness::Stillness::new(max * 2 / 5);
        // 约 12 ms 看一次屏幕（DXGI 没有新帧时几乎零开销）：静止时间连续计量，比固定间隔抽两帧更快也更准
        while start.elapsed() < Duration::from_millis(max) && !(self.stop)() {
            ms(12);
            let current = vision::small_frame();
            let (Some(p), Some(n)) = (&previous, &current) else {
                ms(min);
                return;
            };
            if nimbus_core::image::change_ratio(&p.bgra, &n.bgra, 24) >= 0.001 {
                last_change = Instant::now();
            }
            if let Some(b) = &baseline {
                changed |= nimbus_core::image::change_ratio(&b.bgra, &n.bgra, 24) > 0.01;
            }
            let elapsed = start.elapsed().as_millis() as u64;
            let calm = still.feed(elapsed, &p.bgra, &n.bgra, n.w as usize, n.h as usize);
            if elapsed >= max / 2 && calm >= quiet.max(100) {
                self.settled = true;
                return;
            }
            if last_change.elapsed() >= Duration::from_millis(quiet) && (elapsed >= min || (changed && elapsed >= min / 2)) {
                self.settled = true;
                return;
            }
            previous = current;
        }
    }

    pub fn invoke(&mut self, name: &str, a: &Value, c: &Config) -> R<String> {
        let speed = c.speed();
        let stop = self.stop.clone();
        let s = |k: &str| a[k].as_str().unwrap_or("").to_string();
        // 可能提交或跳转的输入之后，下一次点击必须重新走完整复核
        let keeps_chain = match name {
            "click" => true,
            "type_text" => a["press_enter"] != true && !s("text").contains('\n'),
            "press_keys" => a["keys"].as_array().is_some_and(|k| k.iter().filter_map(Value::as_str).all(|k| k.chars().count() == 1 || ["tab", "backspace", "delete", "space"].contains(&k))),
            _ => false,
        };
        if !keeps_chain {
            self.chain = None;
        }
        match name {
            "observe" => Ok("Re-observed".into()),
            "zoom" => {
                let screen = win::screen();
                let n = |k: &str| a[k].as_f64().filter(|&v| if k.starts_with('x') { win::space().in_range(screen, v, 0.0) } else { win::space().in_range(screen, 0.0, v) }).ok_or(format!("{k} must be a screen coordinate"));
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
                    // 紧跟在连点之后：给输入焦点一点时间
                    if self.chain.is_some_and(|c| c.1.elapsed() < Duration::from_millis(60)) {
                        ms(40);
                    }
                }
                if a["clear"] == true {
                    send_combo("ctrl+a", 0, &*stop)?;
                    send_combo("backspace", 0, &*stop)?;
                }
                note += &self.send_text(&s("text"), &speed)?;
                if a["press_enter"] == true {
                    // 浏览器地址栏会把联想后缀选中补上：回车前按一次 Delete 去掉（没有联想时无副作用）
                    let t = s("text");
                    let process = win::process_name(win::foreground().pid).to_lowercase();
                    if (process.starts_with("msedge") || process.starts_with("chrome")) && !t.contains(char::is_whitespace) && t.contains('.') {
                        ms(120);
                        send_combo("delete", 0, &*stop)?;
                    }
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
                    // 导航键与单个字符按连点间隔发送；其余组合键可能打开窗口，保留原间隔
                    let plain = combo.chars().count() == 1 || ["tab", "up", "down", "left", "right", "backspace", "delete", "space"].contains(&combo.to_lowercase().as_str());
                    ms(if plain && c.flag("batch") { nimbus_core::qwen::click_interval(c.int("clickIntervalMs", 18)) } else { gap });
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
                let end = |prefix: &str| json!({ "element": a[format!("{prefix}_element")], "x": a[format!("{prefix}_x")], "y": a[format!("{prefix}_y")], "view": a["view"] });
                let from = if a["from_x"].is_null() && a["from_element"].is_null() { win::cursor() } else { self.aim(c, &end("from"), true)?.0 };
                let (to, _) = self.aim(c, &end("to"), false)?;
                hide_if_covering(from);
                self.wait_modifiers()?;
                with_modifiers(&a["modifiers"], || {
                    self.move_to(from, &speed, false)?;
                    ms(24);
                    let (down, up) = win::button_flags("left");
                    win::button_at(from, down)?;
                    ms(120);
                    // 无论成败都要松开按键
                    let moved = self.move_to(to, "deliberate", true);
                    ms(120);
                    let released = match &moved {
                        Ok(()) => win::button_at(to, up).or_else(|_| win::mouse(up, 0)),
                        Err(_) => win::mouse(up, 0),
                    };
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
            #[cfg(windows)]
            "run_powershell" => powershell(&s("command"), Duration::from_secs(90), &*stop),
            "run_shell" => shell(&s("command"), Duration::from_secs(90), &*stop),
            "wait" => {
                let total = a["ms"].as_u64().unwrap_or(1000).clamp(100, 10_000);
                let start = Instant::now();
                // 画面变化过、之后连续静止 2.5 秒就提前结束
                let reference = if c.flag("smartWait") && total >= 3000 { vision::small_frame() } else { None };
                let mut last = reference.clone();
                let mut changed_at: Option<Instant> = None;
                let mut still = nimbus_core::stillness::Stillness::new(1500);
                while start.elapsed() < Duration::from_millis(total) && !stop() {
                    ms(100);
                    let (Some(r), Some(l)) = (&reference, &last) else { continue };
                    let Some(now) = vision::small_frame() else { continue };
                    if nimbus_core::image::change_ratio(&l.bgra, &now.bgra, 24) > 0.002 {
                        changed_at = Some(Instant::now());
                    }
                    let differs = nimbus_core::image::change_ratio(&r.bgra, &now.bgra, 24) > 0.01;
                    let calm = still.feed(start.elapsed().as_millis() as u64, &l.bgra, &now.bgra, now.w as usize, now.h as usize);
                    last = Some(now);
                    if differs && (changed_at.is_some_and(|t| t.elapsed() > Duration::from_millis(2500)) || calm >= 2500) {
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
                // 上次做过 OCR 的画面与时间：画面没变就不重复识别
                let mut scanned: Option<(Instant, Frame)> = None;
                loop {
                    if let Some(w) = self.target_window() && self.ui.read(&w, 400).nodes.iter().any(|n| n.el.name.to_lowercase().contains(&needle)) {
                        return Ok(format!("'{}' appeared after {} ms", s("text"), start.elapsed().as_millis()));
                    }
                    // 网页、微信等控件树读不到文字：用本地 OCR 看目标窗口，不必干等到超时
                    if c.flag("localOcr") && self.seen_on_screen(&needle, &mut scanned) {
                        return Ok(format!("'{}' appeared after {} ms (read on screen by local OCR)", s("text"), start.elapsed().as_millis()));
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
            "invalid" => Err(format!("Could not read your tool call: {}. Correct format: {}", cut(&s("raw"), 300), nimbus_core::lenient::EXAMPLE)),
            _ => Err(format!("Unknown tool: {name}")),
        }
    }

    fn seen_on_screen(&self, needle: &str, scanned: &mut Option<(Instant, Frame)>) -> bool {
        let Some(window) = self.target_window() else { return false };
        if scanned.as_ref().is_some_and(|(at, _)| at.elapsed() < Duration::from_millis(400)) {
            return false;
        }
        let Some(now) = vision::small_frame() else { return false };
        if scanned.as_ref().is_some_and(|(_, old)| nimbus_core::image::change_ratio(&old.bgra, &now.bgra, 24) < 0.001) {
            return false;
        }
        *scanned = Some((Instant::now(), now));
        // 本程序的面板上写着要等的文字，必须排除
        let own = own_window().filter(|w| !w.minimized).map(|w| w.rect);
        crate::ocr::read(window.rect.intersect(&win::screen())).is_some_and(|lines| align::visible(needle, &lines, own))
    }

    pub fn drain_refine_log(&self) -> Vec<String> {
        std::mem::take(&mut *self.refine_log.lock().unwrap())
    }

    /// 短文本走 Unicode 按键；长文本或含换行走剪贴板并恢复原内容。
    fn send_text(&mut self, value: &str, speed: &str) -> R<String> {
        let value = value.replace("\r\n", "\n");
        let stop = self.stop.clone();
        // Linux 用 XTEST 直接输入任意文字，不碰剪贴板
        if cfg!(windows) && (value.chars().count() > 40 || value.contains(['\n', '\t'])) {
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

#[cfg(windows)]
pub fn powershell(command: &str, timeout: Duration, stop: &dyn Fn() -> bool) -> R<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let wrapped = format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; if ($PSStyle) {{ $PSStyle.OutputRendering='PlainText' }}; {command}");
    let encoded = B64.encode(wrapped.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>());
    let spawn = |exe: &str| Command::new(exe).args(["-NoProfile", "-NonInteractive", "-OutputFormat", "Text", "-EncodedCommand", &encoded]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000).spawn();
    let child = spawn("pwsh.exe").or_else(|_| spawn("powershell.exe")).map_err(|e| format!("Cannot start PowerShell: {e}"))?;
    collect(child, timeout, stop, |id| {
        let _ = Command::new("taskkill").args(["/T", "/F", "/PID", &id.to_string()]).creation_flags(0x0800_0000).output();
    })
}

/// Windows 版的“原生 Linux 命令”：在 WSL2 里执行（`wsl.exe -e bash -lc`），不经过 PowerShell。
#[cfg(windows)]
pub fn shell(command: &str, timeout: Duration, stop: &dyn Fn() -> bool) -> R<String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    let child = Command::new("wsl.exe").args(["-e", "bash", "-lc", command]).env("WSL_UTF8", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000).spawn().map_err(|e| format!("Cannot start WSL bash: {e}"))?;
    collect(child, timeout, stop, |_| {})
}

/// Linux 版：独立进程组里执行 bash，超时 / 停止时整组终止
#[cfg(not(windows))]
pub fn shell(command: &str, timeout: Duration, stop: &dyn Fn() -> bool) -> R<String> {
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    let child = Command::new("bash").args(["-lc", command]).process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Cannot start bash: {e}"))?;
    collect(child, timeout, stop, |id| unsafe {
        libc::kill(-(id as i32), libc::SIGKILL);
    })
}

/// 读取子进程输出（有上限），超时或停止时终止进程树
fn collect(mut child: std::process::Child, timeout: Duration, stop: &dyn Fn() -> bool, kill_tree: impl Fn(u32)) -> R<String> {
    use std::io::Read;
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
            kill_tree(child.id());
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
