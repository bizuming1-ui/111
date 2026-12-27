//! 用户亲手点击 / 滚轮 / 按键时暂停代理（注入事件忽略）。Esc 由钩子记录，快速点按也不会漏掉。
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

static AT: AtomicU64 = AtomicU64::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static ESCAPE: AtomicBool = AtomicBool::new(false);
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
