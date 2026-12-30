//! Linux 真机点击精度自检：打开一个全屏测试窗口，用代理实际使用的输入路径点击随机点，
//! 逐个核对 X 服务端送达的按键事件坐标与数量。`nimbus selftest [次数]`
use crate::config::Config;
use crate::win;
use nimbus_core::geom::Point;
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
    conn.destroy_window(id).map_err(|v| e(&v))?;
    conn.flush().map_err(|v| e(&v))?;

    let grab = Instant::now();
    let frame = crate::vision::grab()?;
    let grab_ms = grab.elapsed().as_secs_f64() * 1000.0;
    let ok = exact == trials && got.len() == trials && releases == trials;
    let _ = Config::load();
    Ok(format!(
        "{} click precision: {exact}/{trials} exact pixels, {} press / {releases} release events, {click_ms:.2} ms per click\nkeyboard: {keys} key presses delivered for {} characters\ncapture: {}x{} in {grab_ms:.1} ms\nOCR (tesseract): {}",
        if ok { "PASS" } else { "FAIL" },
        got.len(),
        text.chars().count(),
        frame.w,
        frame.h,
        if crate::ocr::available() { "available" } else { "not installed (optional: apt install tesseract-ocr tesseract-ocr-chi-sim)" }
    ))
}
