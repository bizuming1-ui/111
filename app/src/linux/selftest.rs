//! Linux 真机点击精度自检：打开一个全屏测试窗口，用代理实际使用的输入路径点击随机点，
//! 逐个核对 X 服务端送达的按键事件坐标与数量。`nimbus selftest [次数]`
use crate::config::Config;
use crate::tools::Desk;
use crate::win;
use nimbus_core::geom::Point;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{self, ConnectionExt as _};

pub fn run(trials: usize) -> String {
    match check(trials.clamp(4, 2000)) {
        Ok(r) => r,
        Err(e) => format!("FAIL {e}"),
    }
}

fn check(trials: usize) -> Result<String, String> {
    let e = |e: &dyn std::fmt::Display| format!("X11: {e}");
    let (conn, screen) = x11rb::connect(None).map_err(|v| e(&v))?;
    let root = conn.setup().roots[screen].root;
    let s = win::screen();
    let id = conn.generate_id().map_err(|v| e(&v))?;
    let aux = xproto::CreateWindowAux::new().override_redirect(1).background_pixel(0x0020_2024).event_mask(xproto::EventMask::BUTTON_PRESS | xproto::EventMask::BUTTON_RELEASE | xproto::EventMask::KEY_PRESS);
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, id, root, 0, 0, s.w as u16, s.h as u16, 0, xproto::WindowClass::INPUT_OUTPUT, 0, &aux).map_err(|v| e(&v))?;
    conn.map_window(id).map_err(|v| e(&v))?;
    conn.configure_window(id, &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE)).map_err(|v| e(&v))?;
    conn.get_input_focus().map_err(|v| e(&v))?.reply().map_err(|v| e(&v))?;
    std::thread::sleep(Duration::from_millis(600));

    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = |n: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as i32
    };
    let targets: Vec<Point> = (0..trials).map(|_| Point { x: 1 + random(s.w - 2), y: 1 + random(s.h - 2) }).collect();
    let (down, up) = win::button_flags("left");
    let start = Instant::now();
    for p in &targets {
        win::place_cursor(*p)?;
        win::button_at(*p, down)?;
        win::button_at(*p, up)?;
    }
    let click_ms = start.elapsed().as_secs_f64() * 1000.0 / trials as f64;
    // 往返一次：服务端在回复之前发出的事件都已入队
    conn.get_input_focus().map_err(|v| e(&v))?.reply().map_err(|v| e(&v))?;
    std::thread::sleep(Duration::from_millis(50));
    let mut got = Vec::new();
    let mut releases = 0;
    while let Some(ev) = conn.poll_for_event().map_err(|v| e(&v))? {
        match ev {
            Event::ButtonPress(b) => got.push(Point { x: b.root_x as i32, y: b.root_y as i32 }),
            Event::ButtonRelease(_) => releases += 1,
            _ => {}
        }
    }
    let exact = targets.iter().zip(&got).filter(|(a, b)| a == b).count();

    // 文字输入（含中文与符号）
    let _ = conn.set_input_focus(xproto::InputFocus::PARENT, id, x11rb::CURRENT_TIME);
    conn.get_input_focus().map_err(|v| e(&v))?.reply().map_err(|v| e(&v))?;
    let text = "Nimbus 中文输入 1284×37!";
    win::type_unicode(&text.encode_utf16().collect::<Vec<_>>())?;
    std::thread::sleep(Duration::from_millis(200));
    let mut keys = 0;
    while let Some(ev) = conn.poll_for_event().map_err(|v| e(&v))? {
        if let Event::KeyPress(_) = ev {
            keys += 1;
        }
    }
    let (pipeline_ok, pipeline) = pipeline_report(&conn, id)?;

    conn.destroy_window(id).map_err(|v| e(&v))?;
    conn.flush().map_err(|v| e(&v))?;

    let grab = Instant::now();
    let frame = crate::vision::grab()?;
    let grab_ms = grab.elapsed().as_secs_f64() * 1000.0;
    let ok = exact == trials && got.len() == trials && releases == trials && pipeline_ok;
    Ok(format!(
        "{} click precision: {exact}/{trials} exact pixels, {} press / {releases} release events, {click_ms:.2} ms per click\n{pipeline}\nkeyboard: {keys} key presses delivered for {} characters\ncapture: {}x{} in {grab_ms:.1} ms\nOCR (tesseract): {}",
        if ok { "PASS" } else { "FAIL" },
        got.len(),
        text.chars().count(),
        frame.w,
        frame.h,
        if crate::ocr::available() { "available" } else { "not installed (optional: apt install tesseract-ocr tesseract-ocr-chi-sim)" }
    ))
}

/// 走代理真实使用的连点流水线（`Desk` 的 click：复核 → 快速通道），默认速度档（含点击光圈）。
/// 24 个紧挨着的小按钮连点 96 次，逐个核对服务端收到事件的窗口；再让一个按钮在“截图之后”变样，必须拒点。
fn pipeline_report(conn: &(impl Connection + Sync), parent: u32) -> Result<(bool, String), String> {
    const COUNT: usize = 24;
    const CLICKS: usize = 96;
    let e = |e: &dyn std::fmt::Display| format!("X11: {e}");
    let sync = || conn.get_input_focus().map_err(|v| e(&v))?.reply().map_err(|v| e(&v)).map(drop);
    // 按钮随分辨率缩放（与点击复核区域同一基准），1080p 下是 48×20、间距 4 px 的工具栏小按钮
    let k = (win::screen().h as f64 / 1080.0).max(1.0);
    let px = |v: i32| (v as f64 * k) as i32;
    let centre = |i: usize| Point { x: px(200 + (i % 6) as i32 * 52 + 25), y: px(200 + (i / 6) as i32 * 26 + 11) };
    let mut cells = Vec::with_capacity(COUNT);
    for i in 0..COUNT {
        let cell = conn.generate_id().map_err(|v| e(&v))?;
        let c = centre(i);
        let aux = xproto::CreateWindowAux::new().background_pixel(0x0090_9498).border_pixel(0x00F0_F0F0).event_mask(xproto::EventMask::BUTTON_PRESS | xproto::EventMask::BUTTON_RELEASE);
        conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, cell, parent, (c.x - px(24) - 1) as i16, (c.y - px(10) - 1) as i16, px(48) as u16, px(20) as u16, 1, xproto::WindowClass::INPUT_OUTPUT, 0, &aux).map_err(|v| e(&v))?;
        conn.map_window(cell).map_err(|v| e(&v))?;
        cells.push(cell);
    }
    sync()?;
    std::thread::sleep(Duration::from_millis(200));
    while conn.poll_for_event().map_err(|v| e(&v))?.is_some() {}

    let mut c = Config::load();
    win::set_space(c.space());
    for (key, value) in [("speed", json!("fast")), ("batch", json!(true)), ("precision", json!("auto")), ("localOcr", json!(false))] {
        c.set(key, value);
    }
    let args = |i: usize| {
        let (x, y) = win::space().from_screen(win::screen(), centre(i));
        json!({ "x": x, "y": y })
    };
    // 事件队列里的 (按下的窗口列表, 抬起次数)
    let drain = || -> Result<(Vec<u32>, usize), String> {
        sync()?;
        std::thread::sleep(Duration::from_millis(60));
        let (mut pressed, mut released) = (Vec::new(), 0);
        while let Some(ev) = conn.poll_for_event().map_err(|v| e(&v))? {
            match ev {
                Event::ButtonPress(b) => pressed.push(b.event),
                Event::ButtonRelease(_) => released += 1,
                _ => {}
            }
        }
        Ok((pressed, released))
    };

    let mut desk = Desk::new(Arc::new(|| false));
    desk.seen = Some(crate::vision::grab()?);
    let order: Vec<usize> = (0..CLICKS).map(|n| (n * 7) % COUNT).collect();
    let mut refused = 0;
    let mut first_error = String::new();
    let start = Instant::now();
    for &i in &order {
        if let Err(error) = desk.invoke("click", &args(i), &c) {
            refused += 1;
            if first_error.is_empty() {
                first_error = format!(" [{error}]");
            }
        }
    }
    let each = start.elapsed().as_secs_f64() * 1000.0 / CLICKS as f64;
    let (pressed, released) = drain()?;
    let correct = order.iter().zip(&pressed).filter(|(i, w)| cells[**i] == **w).count();
    let burst = correct == CLICKS && pressed.len() == CLICKS && released == CLICKS && refused == 0;

    // 等光圈消失后重新“截图”，点一下建立连点链，再把下一个目标换掉
    std::thread::sleep(Duration::from_millis(500));
    desk.chain = None;
    desk.seen = Some(crate::vision::grab()?);
    let _ = desk.invoke("click", &args(0), &c);
    conn.change_window_attributes(cells[15], &xproto::ChangeWindowAttributesAux::new().background_pixel(0x0010_1010)).map_err(|v| e(&v))?;
    conn.clear_area(false, cells[15], 0, 0, 0, 0).map_err(|v| e(&v))?;
    // 往返一次：改色请求必须已经到达服务端，再开始点
    sync()?;
    std::thread::sleep(Duration::from_millis(250));
    let changed = desk.invoke("click", &args(15), &c);
    let (after, _) = drain()?;
    let guarded = changed.is_err() && !after.contains(&cells[15]);

    // 弹窗出现在“连点间隔的等待期间”（上一下刚按完、这一下还没按）：复核必须贴着按下那一刻做，才看得见
    const LATE: usize = 20;
    let paint = |color: u32| -> Result<(), String> {
        conn.change_window_attributes(cells[15], &xproto::ChangeWindowAttributesAux::new().background_pixel(color)).map_err(|v| e(&v))?;
        conn.clear_area(false, cells[15], 0, 0, 0, 0).map_err(|v| e(&v))?;
        sync()
    };
    let mut caught = 0;
    // 固定用默认间隔，结果才能和别的机器对比
    c.set("clickIntervalMs", json!(18));
    for _ in 0..LATE {
        paint(0x0090_9498)?;
        std::thread::sleep(Duration::from_millis(450));
        desk.chain = None;
        desk.seen = Some(crate::vision::grab()?);
        let _ = desk.invoke("click", &args(0), &c);
        let _ = desk.invoke("click", &args(1), &c);
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(5));
                let _ = paint(0x0010_1010);
            });
            let _ = desk.invoke("click", &args(15), &c);
        });
        let (late, _) = drain()?;
        caught += usize::from(!late.contains(&cells[15]));
    }

    // 远距离往返连点：光标要连续滑过去（中途有多个移动事件），落点与按键数照样一个不差
    const TRAVEL: usize = 40;
    paint(0x0090_9498)?;
    let far = conn.generate_id().map_err(|v| e(&v))?;
    let screen = win::screen();
    let spot = Point { x: screen.w * 3 / 4, y: screen.h * 3 / 4 };
    let aux = xproto::CreateWindowAux::new().background_pixel(0x0090_9498).event_mask(xproto::EventMask::BUTTON_PRESS | xproto::EventMask::BUTTON_RELEASE);
    conn.create_window(x11rb::COPY_DEPTH_FROM_PARENT, far, parent, (spot.x - px(24)) as i16, (spot.y - px(10)) as i16, px(48) as u16, px(20) as u16, 0, xproto::WindowClass::INPUT_OUTPUT, 0, &aux).map_err(|v| e(&v))?;
    conn.map_window(far).map_err(|v| e(&v))?;
    conn.change_window_attributes(parent, &xproto::ChangeWindowAttributesAux::new().event_mask(xproto::EventMask::POINTER_MOTION | xproto::EventMask::BUTTON_PRESS | xproto::EventMask::BUTTON_RELEASE | xproto::EventMask::KEY_PRESS)).map_err(|v| e(&v))?;
    sync()?;
    std::thread::sleep(Duration::from_millis(450));
    desk.chain = None;
    desk.seen = Some(crate::vision::grab()?);
    let (x, y) = win::space().from_screen(screen, spot);
    let far_args = json!({ "x": x, "y": y });
    let _ = desk.invoke("click", &args(0), &c);
    drain()?;
    let (mut travel_refused, start) = (0, Instant::now());
    for n in 0..TRAVEL {
        let next = if n % 2 == 0 { far_args.clone() } else { args(0) };
        travel_refused += usize::from(desk.invoke("click", &next, &c).is_err());
    }
    let travel_each = start.elapsed().as_secs_f64() * 1000.0 / TRAVEL as f64;
    sync()?;
    std::thread::sleep(Duration::from_millis(60));
    let (mut motions, mut hits, mut far_released) = (0usize, 0usize, 0usize);
    while let Some(ev) = conn.poll_for_event().map_err(|v| e(&v))? {
        match ev {
            Event::MotionNotify(_) => motions += 1,
            Event::ButtonPress(b) => hits += usize::from(b.event == if hits % 2 == 0 { far } else { cells[0] }),
            Event::ButtonRelease(_) => far_released += 1,
            _ => {}
        }
    }
    let travelled = hits == TRAVEL && far_released == TRAVEL && travel_refused == 0;
    conn.destroy_window(far).map_err(|v| e(&v))?;

    for cell in cells {
        conn.destroy_window(cell).map_err(|v| e(&v))?;
    }
    sync()?;
    Ok((
        burst && guarded && caught == LATE && travelled,
        format!(
            "agent burst pipeline: {correct}/{CLICKS} on the right button, {} press / {released} release events, {refused} refused{first_error}, {each:.2} ms per click\nchanged-target guard: {}\nchange during the click interval: {caught}/{LATE} refused\nfar-apart clicks: {hits}/{TRAVEL} on target, {travel_refused} refused, {:.1} motion events per click, {travel_each:.1} ms per click",
            pressed.len(),
            if guarded { "PASS (not clicked)" } else { "FAIL (clicked a target that had changed)" },
            motions as f64 / TRAVEL as f64
        ),
    ))
}
