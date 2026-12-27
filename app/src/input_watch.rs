//! 用户亲手点击 / 滚轮 / 按键时暂停代理（注入事件忽略）。Esc 由钩子记录，快速点按也不会漏掉。
use nimbus_core::talk::{Action, Gesture, Mode};
use std::sync::{Mutex, Once, OnceLock};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, AtomicU64, Ordering};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

static AT: AtomicU64 = AtomicU64::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static ESCAPE: AtomicBool = AtomicBool::new(false);
static MODE: AtomicU8 = AtomicU8::new(0);
static GESTURE: Mutex<Option<Gesture>> = Mutex::new(None);
static TALK: OnceLock<fn(bool)> = OnceLock::new();

pub fn on_talk(f: fn(bool)) {
    let _ = TALK.set(f);
}

pub fn set_talk_mode(mode: Mode) {
    MODE.store(match mode { Mode::Off => 0, Mode::Space => 1, Mode::CtrlSpace => 2 }, Ordering::SeqCst);
}

fn mode() -> Mode {
    match MODE.load(Ordering::SeqCst) {
        1 => Mode::Space,
        2 => Mode::CtrlSpace,
        _ => Mode::Off,
    }
}

fn gesture<T>(f: impl FnOnce(&mut Gesture) -> T) -> T {
    f(GESTURE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Gesture::default))
}

/// 返回 true 表示这个按键被“按住说话”拦下。
fn talk_key(k: &KBDLLHOOKSTRUCT, down: bool) -> bool {
    let vk = k.vkCode as u16;
    let other = [0x10, 0x12, 0x5B, 0x5C].iter().any(|&m| crate::win::key_down(m));
    let outcome = gesture(|g| g.key(mode(), crate::now_ms(), vk, down, crate::win::key_down(0x11), other));
    // 锁已释放：补发按键会再次进入本钩子（带注入标记，直接放行）
    for action in &outcome.actions {
        match *action {
            Action::Start => TALK.get().iter().for_each(|f| f(true)),
            Action::End => TALK.get().iter().for_each(|f| f(false)),
            Action::TapSpace => {
                let _ = crate::win::key(nimbus_core::talk::SPACE, false, false);
                let _ = crate::win::key(nimbus_core::talk::SPACE, true, false);
                note(unsafe { GetForegroundWindow().0 as isize });
            }
            Action::PressKey(code) => {
                let _ = crate::win::key(code, false, k.flags.0 & LLKHF_EXTENDED.0 != 0);
                note(unsafe { GetForegroundWindow().0 as isize });
            }
        }
    }
    outcome.swallow
}

fn note(window: isize) {
    WINDOW.store(window, Ordering::SeqCst);
    AT.store(crate::now_ms(), Ordering::SeqCst);
}

unsafe extern "system" fn mouse(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 && matches!(wp.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
            let m = &*(lp.0 as *const MSLLHOOKSTRUCT);
            if m.flags & LLMHF_INJECTED == 0 {
                note(crate::win::root_window_at(nimbus_core::geom::Point { x: m.pt.x, y: m.pt.y }));
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

unsafe extern "system" fn keyboard(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let down = matches!(wp.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        if code >= 0 && (down || matches!(wp.0 as u32, WM_KEYUP | WM_SYSKEYUP)) {
            let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
            if k.flags.0 & LLKHF_INJECTED.0 == 0 {
                if talk_key(k, down) {
                    return LRESULT(1);
                }
                if down {
                    if k.vkCode == 0x1B {
                        ESCAPE.store(true, Ordering::SeqCst);
                    }
                    note(GetForegroundWindow().0 as isize);
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

/// 首次任务开始时安装一次；安装失败时仍有原来的鼠标位移检测。
pub fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // 长按判定的计时器
        std::thread::spawn(|| loop {
            std::thread::sleep(std::time::Duration::from_millis(if mode() == Mode::Off { 250 } else { 20 }));
            if gesture(|g| g.tick(crate::now_ms())).contains(&Action::Start) {
                TALK.get().iter().for_each(|f| f(true));
            }
        });
        std::thread::spawn(|| unsafe {
            let m = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), None, 0);
            let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), None, 0);
            if m.is_err() && k.is_err() {
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
        });
    });
}

/// `since` 之后用户是否在别的窗口上操作过（Nimbus 自己的面板不算）。
pub fn acted_since(since: u64, own: isize) -> bool {
    AT.load(Ordering::SeqCst) > since && (own == 0 || WINDOW.load(Ordering::SeqCst) != own)
}

pub fn take_escape() -> bool {
    ESCAPE.swap(false, Ordering::SeqCst)
}
