//! 用户亲手点击 / 滚轮 / 按键时暂停代理：XInput2 原始事件，忽略来自 XTEST 虚拟设备（即代理自己）的输入。
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xinput::{self, ConnectionExt as _};
use x11rb::protocol::xproto::ConnectionExt as _;

static AT: AtomicU64 = AtomicU64::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static ESCAPE: AtomicBool = AtomicBool::new(false);

fn watch() -> Option<()> {
    // 独立连接：事件循环阻塞不影响输入与截屏
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    conn.xinput_xi_query_version(2, 2).ok()?.reply().ok()?;
    let synthetic: Vec<u16> = conn.xinput_xi_query_device(0u16).ok()?.reply().ok()?.infos.into_iter().filter(|d| String::from_utf8_lossy(&d.name).contains("XTEST")).map(|d| d.deviceid).collect();
    let mask = xinput::EventMask { deviceid: 1, mask: vec![xinput::XIEventMask::RAW_BUTTON_PRESS | xinput::XIEventMask::RAW_KEY_PRESS] };
    conn.xinput_xi_select_events(root, &[mask]).ok()?.check().ok()?;
    let escape = {
        let setup = conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let map = conn.get_keyboard_mapping(min, max - min + 1).ok()?.reply().ok()?;
        map.keysyms.chunks(map.keysyms_per_keycode.max(1) as usize).position(|s| s.first() == Some(&0xff1b)).map_or(9, |i| min as u32 + i as u32)
    };
    loop {
        let (source, key, detail) = match conn.wait_for_event().ok()? {
            Event::XinputRawButtonPress(e) => (e.sourceid, false, e.detail),
            Event::XinputRawKeyPress(e) => (e.sourceid, true, e.detail),
            _ => continue,
        };
        if synthetic.contains(&source) {
            continue;
        }
        if key && detail == escape {
            ESCAPE.store(true, Ordering::SeqCst);
        }
        let p = crate::win::cursor();
        WINDOW.store(crate::win::root_window_at(p), Ordering::SeqCst);
        AT.store(crate::now_ms(), Ordering::SeqCst);
    }
}

pub fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(watch);
    });
}

/// `since` 之后用户是否在别的窗口上操作过（Nimbus 自己的面板不算）。
pub fn acted_since(since: u64, own: isize) -> bool {
    AT.load(Ordering::SeqCst) > since && (own == 0 || WINDOW.load(Ordering::SeqCst) != own)
}

pub fn take_escape() -> bool {
    ESCAPE.swap(false, Ordering::SeqCst)
}
