//! 真机精度自检：真实窗口 + 真实按钮 + 真实 SendInput。
//! 给“模型坐标”加入固定种子的偏差，对比原版算法与新流水线谁点中了目标按钮。
use crate::config::Config;
use crate::tools::Desk;
use crate::win::{self, wide};
use nimbus_core::geom::{Point, legacy_absolute, norm_to_px, px_to_norm, windows_absolute_to_px};
use nimbus_core::target::legacy_resolve;
use serde_json::json;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, COLOR_BTNFACE, HBRUSH, UpdateWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

static CLICKED: AtomicI32 = AtomicI32::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

const NAMES: &[&str] = &["Save", "Delete", "Open", "Copy", "Paste", "Undo", "Redo", "Print", "Share", "Close", "New", "Find", "Cut", "Help", "Send", "Back", "Next", "Stop", "Play", "Edit", "View", "Sort", "Lock", "Zoom"];

unsafe extern "system" fn proc(h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_COMMAND => {
                CLICKED.store((wp.0 & 0xFFFF) as i32, Ordering::SeqCst);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, message, wp, lp),
        }
    }
}

fn button_rect(i: usize) -> (i32, i32, i32, i32) {
    // 6 列、紧挨着的小按钮（间距 2 px），模拟工具栏
    (30 + (i % 6) as i32 * 52, 30 + (i / 6) as i32 * 26, 50, 22)
}

fn open_window() {
    std::thread::spawn(|| unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        let class = w!("NimbusSelfTest");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&wc);
        let Ok(main) = CreateWindowExW(WS_EX_TOPMOST, class, w!("Precision Test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 380, 220, None, None, Some(instance), None) else { return };
        for (i, name) in NAMES.iter().enumerate() {
            let text = wide(name);
            let (x, y, wdt, hgt) = button_rect(i);
            let _ = CreateWindowExW(Default::default(), w!("BUTTON"), PCWSTR(text.as_ptr()), WS_CHILD | WS_VISIBLE, x, y, wdt, hgt, Some(main), Some(HMENU((i + 1) as *mut _)), Some(instance), None);
        }
        let _ = UpdateWindow(main);
        WINDOW.store(main.0 as isize, Ordering::SeqCst);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

fn screen_center(main: isize, i: usize) -> Point {
    let (x, y, w, h) = button_rect(i);
    let mut p = POINT { x: x + w / 2, y: y + h / 2 };
    unsafe {
        let _ = ClientToScreen(win::hwnd(main), &mut p);
    }
    Point { x: p.x, y: p.y }
}

fn clicked_after(expected: usize) -> bool {
    for _ in 0..40 {
        let got = CLICKED.load(Ordering::SeqCst);
        if got != 0 {
            return got == expected as i32 + 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// 两种截屏方式的实际耗时与像素一致性。
fn capture_report() -> String {
    let timed = |f: &dyn Fn() -> bool| {
        let clock = std::time::Instant::now();
        let ok = (0..10).filter(|_| f()).count() == 10;
        ok.then(|| clock.elapsed().as_secs_f64() * 100.0)
    };
    let gdi = timed(&|| win::capture(win::screen()).is_ok()).map_or("failed".into(), |ms| format!("{ms:.1} ms"));
    match timed(&|| crate::capture::duplicated().is_some()) {
        Some(ms) => {
            let difference = match (crate::capture::duplicated(), win::capture(win::screen())) {
                (Some(a), Ok(b)) => crate::capture::mismatch(&a, &b) * 100.0,
                _ => 100.0,
            };
            format!("Screen capture     : DXGI {ms:.1} ms vs GDI {gdi}; pixel difference {difference:.1}%")
        }
        None => format!("Screen capture     : GDI {gdi} (DXGI unavailable here; automatic fallback) [{}]", crate::capture::failure()),
    }
}

/// 多快能知道“屏幕变了”：移动测试窗口，计时到 DXGI 交出新画面。
fn detection_report(main: isize) -> String {
    let Some(before) = crate::capture::poll() else {
        return "\nChange detection   : GDI fallback (DXGI unavailable)".into();
    };
    unsafe {
        let _ = SetWindowPos(win::hwnd(main), None, 60, 60, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
    let clock = std::time::Instant::now();
    while clock.elapsed() < Duration::from_millis(1000) {
        if crate::capture::poll().is_some_and(|g| g != before) {
            return format!("\nChange detection   : {:.1} ms from a window move to a new DXGI frame", clock.elapsed().as_secs_f64() * 1000.0);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    "\nChange detection   : no new DXGI frame within 1 s (check the display driver)".into()
}

pub fn run(trials: usize) -> String {
    open_window();
    for _ in 0..200 {
        if WINDOW.load(Ordering::SeqCst) != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let main = WINDOW.load(Ordering::SeqCst);
    if main == 0 {
        return "FAIL: could not create the test window (is the desktop locked?)".into();
    }
    std::thread::sleep(Duration::from_millis(500));
    win::focus(main);
    std::thread::sleep(Duration::from_millis(300));
    let screen = win::screen();
    let mut c = Config::load();
    c.set("speed", json!("turbo"));
    c.set("precision", json!("auto"));
    c.api_key.clear();
    let mut desk = Desk::new(Arc::new(|| false));
    desk.read_tree();
    let elements = desk.tree.elements();
    let named = elements.iter().filter(|e| NAMES.contains(&e.name.as_str())).count();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut random = move |range: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % (range as u64 * 2 + 1)) as i32 - range
    };
    let (mut old_hits, mut new_hits, mut exact) = (0, 0, 0);
    let mut spent = Duration::ZERO;
    for t in 0..trials {
        let i = (t * 7) % NAMES.len();
        let truth = screen_center(main, i);
        // 模型偏差压力测试：横向 ±36 px、纵向 ±14 px（会落到相邻按钮上），取整到 0-1000
        let noisy = Point { x: truth.x + random(36), y: truth.y + random(14) };
        let (nx, ny) = px_to_norm(screen, noisy);
        let (nx, ny) = (nx.round(), ny.round());
        // 原版：整数归一化 + 邻近吸附 + 四舍五入绝对坐标
        let p = legacy_resolve(norm_to_px(screen, nx, ny), &elements, screen.h);
        let old = Point { x: windows_absolute_to_px(legacy_absolute(p.x, 0, screen.w), 0, screen.w), y: windows_absolute_to_px(legacy_absolute(p.y, 0, screen.h), 0, screen.h) };
        CLICKED.store(0, Ordering::SeqCst);
        if win::place_cursor(old).is_ok() {
            let _ = win::mouse(windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_LEFTDOWN, 0);
            std::thread::sleep(Duration::from_millis(8));
            let _ = win::mouse(windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_LEFTUP, 0);
        }
        old_hits += clicked_after(i) as usize;
        // 新版：目标语义锁定 + 画面复核 + 像素校验
        std::thread::sleep(Duration::from_millis(40));
        desk.seen = crate::vision::grab().ok();
        CLICKED.store(0, Ordering::SeqCst);
        let args = json!({ "x": nx, "y": ny, "target": NAMES[i] });
        // 与任务中的顺序一致：先备好稳定判定基线，再执行点击
        let clock = std::time::Instant::now();
        desk.arm_baseline("click", &args, &c);
        let result = desk.invoke("click", &args, &c);
        spent += clock.elapsed();
        new_hits += clicked_after(i) as usize;
        exact += result.is_ok() as usize;
        std::thread::sleep(Duration::from_millis(win::double_click_ms().min(120)));
    }
    // 目标跟随：截图之后整个窗口移动了
    desk.seen = crate::vision::grab().ok();
    let before = screen_center(main, 8);
    let (nx, ny) = px_to_norm(screen, before);
    unsafe {
        let _ = SetWindowPos(win::hwnd(main), None, 130, 140, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
    std::thread::sleep(Duration::from_millis(400));
    CLICKED.store(0, Ordering::SeqCst);
    let mut no_tree = c.clone();
    no_tree.set("precision", json!("off"));
    let moved = desk.invoke("click", &json!({ "x": nx, "y": ny, "target": NAMES[8] }), &no_tree);
    let followed = clicked_after(8);
    let safe = followed || (moved.is_err() && CLICKED.load(Ordering::SeqCst) == 0);
    let detection = detection_report(main);
    unsafe {
        let _ = PostMessageW(Some(win::hwnd(main)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    let pct = |n: usize| n * 100 / trials.max(1);
    let capture = format!("Click latency      : {:.1} ms average (speed=turbo)\n{}", spent.as_secs_f64() * 1000.0 / trials.max(1) as f64, capture_report()) + &detection;
    format!(
        "Screen {}x{}  |  Controls read: {named}/{}\nOriginal algorithm : {old_hits}/{trials} hit ({}%)\nNimbus 2 pipeline  : {new_hits}/{trials} hit ({}%)  (executed without error: {exact})\nMoved-target check : {} ({})\n{capture}\n{}",
        screen.w,
        screen.h,
        NAMES.len(),
        pct(old_hits),
        pct(new_hits),
        if safe { "PASS" } else { "FAIL" },
        match (&moved, followed) {
            (_, true) => "followed the target to its new position".to_string(),
            (Err(e), _) => format!("refused safely: {e}"),
            (Ok(r), _) => r.clone(),
        },
        if named == 0 { "WARNING: no controls could be read; semantic locking was not exercised on this system" } else { "OK" }
    )
}
//! 真机精度自检：真实窗口 + 真实按钮 + 真实 SendInput。
//! 给“模型坐标”加入固定种子的偏差，对比原版算法与新流水线谁点中了目标按钮。
use crate::config::Config;
use crate::tools::Desk;
use crate::win::{self, wide};
use nimbus_core::geom::{Point, legacy_absolute, norm_to_px, px_to_norm, windows_absolute_to_px};
use nimbus_core::target::legacy_resolve;
use serde_json::json;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, COLOR_BTNFACE, HBRUSH, UpdateWindow};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

static CLICKED: AtomicI32 = AtomicI32::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);

const NAMES: &[&str] = &["Save", "Delete", "Open", "Copy", "Paste", "Undo", "Redo", "Print", "Share", "Close", "New", "Find", "Cut", "Help", "Send", "Back", "Next", "Stop", "Play", "Edit", "View", "Sort", "Lock", "Zoom"];

unsafe extern "system" fn proc(h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_COMMAND => {
                CLICKED.store((wp.0 & 0xFFFF) as i32, Ordering::SeqCst);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, message, wp, lp),
        }
    }
}

fn button_rect(i: usize) -> (i32, i32, i32, i32) {
    // 6 列、紧挨着的小按钮（间距 2 px），模拟工具栏
    (30 + (i % 6) as i32 * 52, 30 + (i / 6) as i32 * 26, 50, 22)
}

fn open_window() {
    std::thread::spawn(|| unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        let class = w!("NimbusSelfTest");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hbrBackground: HBRUSH((COLOR_BTNFACE.0 + 1) as *mut _), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&wc);
        let Ok(main) = CreateWindowExW(WS_EX_TOPMOST, class, w!("Precision Test"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 80, 80, 380, 220, None, None, Some(instance), None) else { return };
        for (i, name) in NAMES.iter().enumerate() {
            let text = wide(name);
            let (x, y, wdt, hgt) = button_rect(i);
            let _ = CreateWindowExW(Default::default(), w!("BUTTON"), PCWSTR(text.as_ptr()), WS_CHILD | WS_VISIBLE, x, y, wdt, hgt, Some(main), Some(HMENU((i + 1) as *mut _)), Some(instance), None);
        }
        let _ = UpdateWindow(main);
        WINDOW.store(main.0 as isize, Ordering::SeqCst);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

fn screen_center(main: isize, i: usize) -> Point {
    let (x, y, w, h) = button_rect(i);
    let mut p = POINT { x: x + w / 2, y: y + h / 2 };
    unsafe {
        let _ = ClientToScreen(win::hwnd(main), &mut p);
    }
    Point { x: p.x, y: p.y }
}

fn clicked_after(expected: usize) -> bool {
    for _ in 0..40 {
        let got = CLICKED.load(Ordering::SeqCst);
        if got != 0 {
            return got == expected as i32 + 1;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// 两种截屏方式的实际耗时与像素一致性。
fn capture_report() -> String {
    let timed = |f: &dyn Fn() -> bool| {
        let clock = std::time::Instant::now();
        let ok = (0..10).filter(|_| f()).count() == 10;
        ok.then(|| clock.elapsed().as_secs_f64() * 100.0)
    };
    let gdi = timed(&|| win::capture(win::screen()).is_ok()).map_or("failed".into(), |ms| format!("{ms:.1} ms"));
    match timed(&|| crate::capture::duplicated().is_some()) {
        Some(ms) => {
            let difference = match (crate::capture::duplicated(), win::capture(win::screen())) {
                (Some(a), Ok(b)) => crate::capture::mismatch(&a, &b) * 100.0,
                _ => 100.0,
            };
            format!("Screen capture     : DXGI {ms:.1} ms vs GDI {gdi}; pixel difference {difference:.1}%")
        }
        None => format!("Screen capture     : GDI {gdi} (DXGI unavailable here; automatic fallback) [{}]", crate::capture::failure()),
    }
}

/// 多快能知道“屏幕变了”：移动测试窗口，计时到 DXGI 交出新画面。
fn detection_report(main: isize) -> String {
    let Some(before) = crate::capture::poll() else {
        return "\nChange detection   : GDI fallback (DXGI unavailable)".into();
    };
    unsafe {
        let _ = SetWindowPos(win::hwnd(main), None, 60, 60, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
    let clock = std::time::Instant::now();
    while clock.elapsed() < Duration::from_millis(1000) {
        if crate::capture::poll().is_some_and(|g| g != before) {
            return format!("\nChange detection   : {:.1} ms from a window move to a new DXGI frame", clock.elapsed().as_secs_f64() * 1000.0);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    "\nChange detection   : no new DXGI frame within 1 s (check the display driver)".into()
}

pub fn run(trials: usize) -> String {
    open_window();
    for _ in 0..200 {
        if WINDOW.load(Ordering::SeqCst) != 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let main = WINDOW.load(Ordering::SeqCst);
    if main == 0 {
        return "FAIL: could not create the test window (is the desktop locked?)".into();
    }
    std::thread::sleep(Duration::from_millis(500));
    win::focus(main);
    std::thread::sleep(Duration::from_millis(300));
    let screen = win::screen();
    let mut c = Config::load();
    c.set("speed", json!("turbo"));
    c.set("precision", json!("auto"));
    c.api_key.clear();
    let mut desk = Desk::new(Arc::new(|| false));
    desk.read_tree();
    let elements = desk.tree.elements();
    let named = elements.iter().filter(|e| NAMES.contains(&e.name.as_str())).count();
    let mut seed = 0x2545F4914F6CDD1Du64;
    let mut random = move |range: i32| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % (range as u64 * 2 + 1)) as i32 - range
    };
    let (mut old_hits, mut new_hits, mut exact) = (0, 0, 0);
    let mut spent = Duration::ZERO;
    for t in 0..trials {
        let i = (t * 7) % NAMES.len();
        let truth = screen_center(main, i);
        // 模型偏差压力测试：横向 ±36 px、纵向 ±14 px（会落到相邻按钮上），取整到 0-1000
        let noisy = Point { x: truth.x + random(36), y: truth.y + random(14) };
        let (nx, ny) = px_to_norm(screen, noisy);
        let (nx, ny) = (nx.round(), ny.round());
        // 原版：整数归一化 + 邻近吸附 + 四舍五入绝对坐标
        let p = legacy_resolve(norm_to_px(screen, nx, ny), &elements, screen.h);
        let old = Point { x: windows_absolute_to_px(legacy_absolute(p.x, 0, screen.w), 0, screen.w), y: windows_absolute_to_px(legacy_absolute(p.y, 0, screen.h), 0, screen.h) };
        CLICKED.store(0, Ordering::SeqCst);
        if win::place_cursor(old).is_ok() {
            let _ = win::mouse(windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_LEFTDOWN, 0);
            std::thread::sleep(Duration::from_millis(8));
            let _ = win::mouse(windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_LEFTUP, 0);
        }
        old_hits += clicked_after(i) as usize;
        // 新版：目标语义锁定 + 画面复核 + 像素校验
        std::thread::sleep(Duration::from_millis(40));
        desk.seen = crate::vision::grab().ok();
        CLICKED.store(0, Ordering::SeqCst);
        let args = json!({ "x": nx, "y": ny, "target": NAMES[i] });
        // 与任务中的顺序一致：先备好稳定判定基线，再执行点击
        let clock = std::time::Instant::now();
        desk.arm_baseline("click", &args, &c);
        let result = desk.invoke("click", &args, &c);
        spent += clock.elapsed();
        new_hits += clicked_after(i) as usize;
        exact += result.is_ok() as usize;
        std::thread::sleep(Duration::from_millis(win::double_click_ms().min(120)));
    }
    // 目标跟随：截图之后整个窗口移动了
    desk.seen = crate::vision::grab().ok();
    let before = screen_center(main, 8);
    let (nx, ny) = px_to_norm(screen, before);
    unsafe {
        let _ = SetWindowPos(win::hwnd(main), None, 130, 140, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    }
    std::thread::sleep(Duration::from_millis(400));
    CLICKED.store(0, Ordering::SeqCst);
    let mut no_tree = c.clone();
    no_tree.set("precision", json!("off"));
    let moved = desk.invoke("click", &json!({ "x": nx, "y": ny, "target": NAMES[8] }), &no_tree);
    let followed = clicked_after(8);
    let safe = followed || (moved.is_err() && CLICKED.load(Ordering::SeqCst) == 0);
    let detection = detection_report(main);
    unsafe {
        let _ = PostMessageW(Some(win::hwnd(main)), WM_CLOSE, WPARAM(0), LPARAM(0));
    }
    let pct = |n: usize| n * 100 / trials.max(1);
    let capture = format!("Click latency      : {:.1} ms average (speed=turbo)\n{}", spent.as_secs_f64() * 1000.0 / trials.max(1) as f64, capture_report()) + &detection;
    format!(
        "Screen {}x{}  |  Controls read: {named}/{}\nOriginal algorithm : {old_hits}/{trials} hit ({}%)\nNimbus 2 pipeline  : {new_hits}/{trials} hit ({}%)  (executed without error: {exact})\nMoved-target check : {} ({})\n{capture}\n{}",
        screen.w,
        screen.h,
        NAMES.len(),
        pct(old_hits),
        pct(new_hits),
        if safe { "PASS" } else { "FAIL" },
        match (&moved, followed) {
            (_, true) => "followed the target to its new position".to_string(),
            (Err(e), _) => format!("refused safely: {e}"),
            (Ok(r), _) => r.clone(),
        },
        if named == 0 { "WARNING: no controls could be read; semantic locking was not exercised on this system" } else { "OK" }
    )
}
