//! Linux（X11 / XWayland / Xephyr / Xvfb）版系统层：与 `win.rs` 同名同签名，上层代码原样复用。
//! 鼠标键盘走 XTEST 扩展（原生协议，不启动任何外部进程），每次按下 / 抬起后做一次往返确认服务端已处理。
use nimbus_core::geom::{Point, Rect};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::Event;
use x11rb::protocol::shm::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{self, ConnectionExt as _};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

pub type R<T> = Result<T, String>;

pub struct X {
    pub conn: RustConnection,
    pub root: xproto::Window,
    pub screen: usize,
    atoms: Mutex<HashMap<&'static str, u32>>,
}

static X11: LazyLock<R<X>> = LazyLock::new(|| {
    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("Cannot open the X display (DISPLAY={}): {e}", std::env::var("DISPLAY").unwrap_or_default()))?;
    let root = conn.setup().roots[screen].root;
    conn.xtest_get_version(2, 2).map_err(err)?.reply().map_err(|e| format!("The X server has no XTEST extension: {e}"))?;
    Ok(X { conn, root, screen, atoms: Default::default() })
});

pub fn x() -> R<&'static X> {
    X11.as_ref().map_err(Clone::clone)
}

fn err(e: impl std::fmt::Display) -> String {
    format!("X11: {e}")
}

impl X {
    pub fn atom(&self, name: &'static str) -> u32 {
        if let Some(a) = self.atoms.lock().unwrap().get(name) {
            return *a;
        }
        let a = self.conn.intern_atom(false, name.as_bytes()).ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.atom);
        self.atoms.lock().unwrap().insert(name, a);
        a
    }
    /// 往返一次：保证此前发出的请求已被服务端处理
    pub fn sync(&self) -> R<()> {
        self.conn.get_input_focus().map_err(err)?.reply().map_err(err)?;
        Ok(())
    }
    fn property32(&self, w: xproto::Window, name: &'static str) -> Vec<u32> {
        self.conn.get_property(false, w, self.atom(name), xproto::AtomEnum::ANY, 0, 4096).ok().and_then(|c| c.reply().ok()).and_then(|r| r.value32().map(|v| v.collect())).unwrap_or_default()
    }
    fn text_property(&self, w: xproto::Window, atom: u32) -> String {
        self.conn.get_property(false, w, atom, xproto::AtomEnum::ANY, 0, 1024).ok().and_then(|c| c.reply().ok()).map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default()
    }
    fn client_message(&self, w: xproto::Window, kind: &'static str, data: [u32; 5]) -> R<()> {
        let event = xproto::ClientMessageEvent::new(32, w, self.atom(kind), data);
        self.conn.send_event(false, self.root, xproto::EventMask::SUBSTRUCTURE_REDIRECT | xproto::EventMask::SUBSTRUCTURE_NOTIFY, event).map_err(err)?;
        self.conn.flush().map_err(err)
    }
}

pub fn init() {}

pub fn keep_awake(on: bool) {
    // 任务期间复位屏保计时（无屏保时什么都不做）
    if on && let Ok(x) = x() {
        let _ = x.conn.force_screen_saver(xproto::ScreenSaver::RESET);
        let _ = x.conn.flush();
    }
}

static NORM_SPACE: AtomicBool = AtomicBool::new(false);

pub fn space() -> nimbus_core::space::Space {
    use nimbus_core::space::Space;
    if NORM_SPACE.load(Ordering::Relaxed) { Space::Norm } else { Space::Pixel }
}

pub fn set_space(s: nimbus_core::space::Space) {
    NORM_SPACE.store(s == nimbus_core::space::Space::Norm, Ordering::Relaxed);
}

pub fn screen() -> Rect {
    let Ok(x) = x() else { return Rect::new(0, 0, 1, 1) };
    let geometry = x.conn.get_geometry(x.root).ok().and_then(|c| c.reply().ok());
    geometry.map_or_else(
        || {
            let s = &x.conn.setup().roots[x.screen];
            Rect::new(0, 0, s.width_in_pixels as i32, s.height_in_pixels as i32)
        },
        |g| Rect::new(0, 0, g.width as i32, g.height as i32),
    )
}

#[derive(Clone)]
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub bgra: std::sync::Arc<Vec<u8>>,
}

/// MIT-SHM 共享内存段（memfd）：X 服务端直接把像素写进来，整屏不再经过套接字传输。
struct Shm {
    seg: shm::Seg,
    ptr: *mut u8,
    len: usize,
}
// 映射区只在持有 `SHM` 锁时访问
unsafe impl Send for Shm {}

#[derive(Default)]
struct ShmState {
    area: Option<Shm>,
    /// 服务端不支持（远程显示、旧版本）：以后一直走 `GetImage`
    unavailable: bool,
}

static SHM: LazyLock<Mutex<ShmState>> = LazyLock::new(Default::default);

impl Shm {
    fn new(x: &X, len: usize) -> Option<Shm> {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        x.conn.extension_information(shm::X11_EXTENSION_NAME).ok()??;
        let version = x.conn.shm_query_version().ok()?.reply().ok()?;
        if (version.major_version, version.minor_version) < (1, 2) {
            return None;
        }
        let raw = unsafe { libc::memfd_create(c"nimbus-frame".as_ptr(), libc::MFD_CLOEXEC) };
        if raw < 0 {
            return None;
        }
        let fd = unsafe { OwnedFd::from_raw_fd(raw) };
        if unsafe { libc::ftruncate(fd.as_raw_fd(), len as libc::off_t) } != 0 {
            return None;
        }
        let ptr = unsafe { libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd.as_raw_fd(), 0) };
        if ptr == libc::MAP_FAILED {
            return None;
        }
        let area = Shm { seg: x.conn.generate_id().ok()?, ptr: ptr.cast(), len };
        x.conn.shm_attach_fd(area.seg, fd, false).ok()?.check().ok()?;
        Some(area)
    }
    fn release(self, x: &X) {
        let _ = x.conn.shm_detach(self.seg);
        unsafe { libc::munmap(self.ptr.cast(), self.len) };
    }
}

/// 经共享内存截取 `r`（必须在屏幕内），按行交给 `use_pixels`。`false` = 不可用，调用方改走 `GetImage`。
fn capture_shm(x: &X, r: Rect, use_pixels: impl FnOnce(&[u8])) -> bool {
    let len = r.w as usize * r.h as usize * 4;
    let mut state = SHM.lock().unwrap_or_else(|e| e.into_inner());
    if state.unavailable || std::env::var_os("NIMBUS_NO_SHM").is_some() {
        return false;
    }
    if state.area.as_ref().is_none_or(|a| a.len < len) {
        if let Some(old) = state.area.take() {
            old.release(x);
        }
        let s = screen();
        state.area = Shm::new(x, len.max(s.w as usize * s.h as usize * 4));
    }
    let Some(area) = &state.area else {
        state.unavailable = true;
        return false;
    };
    let reply = x.conn.shm_get_image(x.root, r.x as i16, r.y as i16, r.w as u16, r.h as u16, !0, u8::from(xproto::ImageFormat::Z_PIXMAP), area.seg, 0).ok().and_then(|c| c.reply().ok());
    // 只接受 32 位像素；分辨率中途变化等错误本次回退，下次再试
    if reply.is_none_or(|i| i.size as usize != len) {
        return false;
    }
    use_pixels(unsafe { std::slice::from_raw_parts(area.ptr, len) });
    true
}

/// 按原始分辨率截取区域（超出屏幕的部分补黑）。
pub fn capture(r: Rect) -> R<Frame> {
    if r.w <= 0 || r.h <= 0 {
        return Err("Capture region is empty".into());
    }
    let x = x()?;
    let inside = r.intersect(&screen());
    let mut out = Vec::new();
    if inside.w > 0 && inside.h > 0 {
        let row = inside.w as usize * 4;
        let mut place = |data: &[u8]| {
            if inside == r {
                // 整块都在屏幕内：直接复制，省掉一次整屏清零
                out = data[..row * inside.h as usize].to_vec();
                return;
            }
            out = vec![0u8; (r.w * r.h * 4) as usize];
            for y in 0..inside.h as usize {
                let at = ((y + (inside.y - r.y) as usize) * r.w as usize + (inside.x - r.x) as usize) * 4;
                out[at..at + row].copy_from_slice(&data[y * row..(y + 1) * row]);
            }
        };
        if !capture_shm(x, inside, &mut place) {
            let image = x
                .conn
                .get_image(xproto::ImageFormat::Z_PIXMAP, x.root, inside.x as i16, inside.y as i16, inside.w as u16, inside.h as u16, !0)
                .map_err(err)?
                .reply()
                .map_err(|e| format!("Screen capture failed: {e} (rootless XWayland cannot be captured; use the Nimbus desktop started by run.sh)"))?;
            if image.data.len() < row * inside.h as usize {
                return Err("Screen capture failed: this X server is not 24/32-bit".into());
            }
            place(&image.data);
        }
        // 只给屏幕内的像素补不透明度，屏幕外保持全 0
        for y in 0..inside.h as usize {
            let at = ((y + (inside.y - r.y) as usize) * r.w as usize + (inside.x - r.x) as usize) * 4;
            for px in out[at..at + row].chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
    } else {
        out = vec![0u8; (r.w * r.h * 4) as usize];
    }
    Ok(Frame { w: r.w, h: r.h, bgra: out.into() })
}

/// 5×7 点阵数字（放大图与标尺只需要数字和负号）
const DIGITS: [[u8; 7]; 11] = [
    [14, 17, 19, 21, 25, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [31, 2, 4, 2, 1, 17, 14], [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12], [0, 0, 0, 31, 0, 0, 0],
];

pub fn draw_labels(frame: &mut Frame, labels: &[(i32, i32, String)], lines: &[(i32, i32, i32, i32)]) {
    let (w, h) = (frame.w, frame.h);
    let buf = std::sync::Arc::make_mut(&mut frame.bgra);
    let mut dot = |x: i32, y: i32, c: [u8; 4]| {
        if x >= 0 && y >= 0 && x < w && y < h {
            let i = ((y * w + x) * 4) as usize;
            buf[i..i + 4].copy_from_slice(&c);
        }
    };
    for &(x1, y1, x2, y2) in lines {
        let n = (x2 - x1).abs().max((y2 - y1).abs()).max(1);
        for i in 0..=n {
            dot(x1 + (x2 - x1) * i / n, y1 + (y2 - y1) * i / n, [0xFF, 0xD6, 0x0A, 255]);
        }
    }
    for (lx, ly, text) in labels {
        for (k, c) in text.chars().enumerate() {
            let Some(glyph) = c.to_digit(10).map(|d| d as usize).or((c == '-').then_some(10)).map(|i| DIGITS[i]) else { continue };
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..5 {
                    if bits & (16 >> col) != 0 {
                        for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                            dot(lx + k as i32 * 12 + col * 2 + sx, ly + row as i32 * 2 + sy, [255, 255, 255, 255]);
                        }
                    }
                }
            }
        }
    }
}

// ── 输入（XTEST） ──
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MouseFlag(pub u8, pub bool);
/// 滚轮：`mouse(MOUSEEVENTF_WHEEL, ±120)`
pub const MOUSEEVENTF_WHEEL: MouseFlag = MouseFlag(4, true);
pub const MOUSEEVENTF_HWHEEL: MouseFlag = MouseFlag(6, true);

const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION: u8 = 6;

/// 一组 XTEST 事件连续发出，只做一次往返确认；任何一个被拒绝都会报错。
fn fake_all(x: &X, events: &[(u8, u8, Point)]) -> R<()> {
    let sent = events
        .iter()
        .map(|&(kind, detail, p)| x.conn.xtest_fake_input(kind, detail, 0, if kind == MOTION { x.root } else { 0 }, p.x as i16, p.y as i16, 0).map_err(err))
        .collect::<R<Vec<_>>>()?;
    // 第一个 `check` 触发一次往返，其余随之确定，不再产生额外往返
    sent.into_iter().try_for_each(|c| c.check().map_err(|e| format!("Input rejected by the X server: {e}")))
}

fn fake(x: &X, kind: u8, detail: u8, p: Point) -> R<()> {
    fake_all(x, &[(kind, detail, p)])
}

pub fn mouse(flags: MouseFlag, data: i32) -> R<()> {
    let x = x()?;
    let zero = Point { x: 0, y: 0 };
    if flags.1 && flags.0 >= 4 {
        // 4 上 5 下 6 左 7 右
        let button = match (flags.0, data > 0) {
            (4, true) => 4,
            (4, false) => 5,
            (_, true) => 7,
            _ => 6,
        };
        fake_all(x, &[(BUTTON_PRESS, button, zero), (BUTTON_RELEASE, button, zero)])
    } else {
        fake(x, if flags.1 { BUTTON_PRESS } else { BUTTON_RELEASE }, flags.0, zero)
    }
}

/// 移动与按键连续发出：X 服务端按请求顺序处理，按下 / 抬起一定落在 `p`。
pub fn button_at(p: Point, flags: MouseFlag) -> R<()> {
    let x = x()?;
    fake_all(x, &[(MOTION, 0, p), (if flags.1 { BUTTON_PRESS } else { BUTTON_RELEASE }, flags.0, p)])
}

/// 逻辑按键 → (按下, 抬起)。左右手互换由 X 的指针映射处理。
pub fn button_flags(button: &str) -> (MouseFlag, MouseFlag) {
    let b = match button {
        "middle" => 2,
        "right" => 3,
        _ => 1,
    };
    (MouseFlag(b, true), MouseFlag(b, false))
}

pub fn double_click_box() -> (i32, i32) {
    (6, 6)
}

pub fn double_click_ms() -> u64 {
    400
}

/// Linux 没有“管理员窗口静默丢弃输入”的机制
pub fn blocks_input(_h: isize) -> bool {
    false
}

pub fn move_absolute(p: Point) -> R<()> {
    let x = x()?;
    fake(x, MOTION, 0, p)
}

pub fn cursor() -> Point {
    x().ok().and_then(|x| x.conn.query_pointer(x.root).ok()?.reply().ok()).map_or(Point { x: 0, y: 0 }, |r| Point { x: r.root_x as i32, y: r.root_y as i32 })
}

pub fn place_cursor(p: Point) -> R<()> {
    for _ in 0..3 {
        move_absolute(p)?;
        if cursor() == p {
            return Ok(());
        }
        sleep(Duration::from_millis(2));
    }
    let at = cursor();
    if (at.x - p.x).abs() <= 1 && (at.y - p.y).abs() <= 1 { Ok(()) } else { Err(format!("Cursor could not reach ({}, {}); it is at ({}, {}). Another program may be holding the mouse", p.x, p.y, at.x, at.y)) }
}

/// 最小急动度轨迹（与 Windows 版一致）
pub fn glide(to: Point, duration_ms: u64, dragging: bool) -> R<()> {
    let from = cursor();
    let (dx, dy) = ((to.x - from.x) as f64, (to.y - from.y) as f64);
    let length = (dx * dx + dy * dy).sqrt();
    let arc = if !dragging && length > 400.0 { (length * 0.025).min(24.0) } else { 0.0 };
    let (ax, ay) = if arc > 0.0 { (-dy / length * arc, dx / length * arc) } else { (0.0, 0.0) };
    let start = Instant::now();
    while duration_ms > 0 {
        let t = start.elapsed().as_secs_f64() * 1000.0 / duration_ms as f64;
        if t >= 1.0 {
            break;
        }
        let e = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let bend = (std::f64::consts::PI * e).sin();
        move_absolute(Point { x: (from.x as f64 + dx * e + ax * bend).round() as i32, y: (from.y as f64 + dy * e + ay * bend).round() as i32 })?;
        sleep(Duration::from_millis(7));
    }
    place_cursor(to)
}

// ── 键盘 ──
struct Keymap {
    /// keysym → (keycode, 需要 Shift)
    by_sym: HashMap<u32, (u8, bool)>,
    spare: Vec<u8>,
    per_code: u8,
}

static KEYMAP: Mutex<Option<Arc<Keymap>>> = Mutex::new(None);

/// 永远不占用的空闲键码数
const RESERVED: usize = 4;

/// 本程序临时占用过的键码记在根窗口属性里：重启后可以安全回收，绝不动用户布局里的键。
const OWNED: &str = "_NIMBUS_KEYCODES";

/// 键盘映射带缓存：收到 `MappingNotify`（布局切换、本程序改键）才重新读取。
fn keymap(x: &X) -> R<Arc<Keymap>> {
    let mut slot = KEYMAP.lock().unwrap_or_else(|e| e.into_inner());
    while let Ok(Some(event)) = x.conn.poll_for_event() {
        if matches!(event, Event::MappingNotify(_)) {
            *slot = None;
        }
    }
    if let Some(map) = slot.as_ref() {
        return Ok(map.clone());
    }
    let setup = x.conn.setup();
    let (min, max) = (setup.min_keycode, setup.max_keycode);
    let reply = x.conn.get_keyboard_mapping(min, max - min + 1).map_err(err)?.reply().map_err(err)?;
    let per = reply.keysyms_per_keycode.max(1) as usize;
    let owned = x.property32(x.root, OWNED);
    let mut by_sym = HashMap::new();
    let mut spare = Vec::new();
    for (i, syms) in reply.keysyms.chunks(per).enumerate() {
        let code = min + i as u8;
        if syms.iter().all(|&s| s == 0) {
            spare.push(code);
            continue;
        }
        // 以前映射上的字符：直接可用，也可以回收改作他用
        if owned.contains(&u32::from(code)) && syms[0] >= 0x0100_0000 && syms.iter().all(|&s| s == 0 || s == syms[0]) {
            spare.push(code);
        }
        by_sym.entry(syms[0]).or_insert((code, false));
        if let Some(&shifted) = syms.get(1).filter(|&&s| s != 0) {
            by_sym.entry(shifted).or_insert((code, true));
        }
    }
    // 始终给别的程序（输入法、其他自动化工具）留几个全空键码
    let empty: Vec<u8> = reply.keysyms.chunks(per).enumerate().filter(|(_, syms)| syms.iter().all(|&s| s == 0)).map(|(i, _)| min + i as u8).collect();
    let used_by_us = spare.len() - empty.len();
    if used_by_us + empty.len() > RESERVED * 2 {
        let keep: Vec<u8> = empty.iter().rev().take(RESERVED).copied().collect();
        spare.retain(|c| !keep.contains(c));
    }
    let map = Arc::new(Keymap { by_sym, spare, per_code: reply.keysyms_per_keycode });
    *slot = Some(map.clone());
    Ok(map)
}

fn forget_keymap() {
    *KEYMAP.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn modifier_mask(x: &X) -> u16 {
    x.conn.query_pointer(x.root).ok().and_then(|c| c.reply().ok()).map_or(0, |r| u16::from(r.mask))
}

/// Shift / Ctrl / Alt / Super 是否有任何一个按着（左右两侧都算，一次往返）。
pub fn modifiers_down() -> bool {
    use xproto::KeyButMask as M;
    x().is_ok_and(|x| modifier_mask(x) & u16::from(M::SHIFT | M::CONTROL | M::MOD1 | M::MOD4) != 0)
}

/// Windows 虚拟键码（上层沿用的键名表）→ X keysym
fn keysym(vk: u16) -> Option<u32> {
    Some(match vk {
        0x0D => 0xff0d,
        0x09 => 0xff09,
        0x1B => 0xff1b,
        0x20 => 0x20,
        0x08 => 0xff08,
        0x2E => 0xffff,
        0x2D => 0xff63,
        0x26 => 0xff52,
        0x28 => 0xff54,
        0x25 => 0xff51,
        0x27 => 0xff53,
        0x24 => 0xff50,
        0x23 => 0xff57,
        0x21 => 0xff55,
        0x22 => 0xff56,
        0x2C => 0xff61,
        0x14 => 0xffe5,
        0x11 => 0xffe3,
        0x10 => 0xffe1,
        0x12 => 0xffe9,
        0x5B => 0xffeb,
        0x5D => 0xff67,
        0xBB => b'=' as u32,
        0xBD => b'-' as u32,
        0xBC => b',' as u32,
        0xBE => b'.' as u32,
        0xBF => b'/' as u32,
        0xBA => b';' as u32,
        0xC0 => b'`' as u32,
        0xDB => b'[' as u32,
        0xDC => b'\\' as u32,
        0xDD => b']' as u32,
        0xDE => b'\'' as u32,
        0x30..=0x39 => vk as u32,
        0x41..=0x5A => vk as u32 + 32,
        0x70..=0x87 => 0xffbe + (vk as u32 - 0x70),
        _ => return None,
    })
}

pub fn key_down(vk: u16) -> bool {
    let Ok(x) = x() else { return false };
    let (Some(sym), Ok(map)) = (keysym(vk), keymap(x)) else { return false };
    let Some(&(code, _)) = map.by_sym.get(&sym) else { return false };
    x.conn.query_keymap().ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.keys[code as usize / 8] & (1 << (code % 8)) != 0)
}

pub fn key(vk: u16, up: bool, _extended: bool) -> R<()> {
    let x = x()?;
    let sym = keysym(vk).ok_or_else(|| format!("No X key for virtual key {vk:#x}"))?;
    let map = keymap(x)?;
    let &(code, _) = map.by_sym.get(&sym).ok_or_else(|| format!("The current keyboard layout has no key for keysym {sym:#x}"))?;
    fake(x, if up { KEY_RELEASE } else { KEY_PRESS }, code, Point { x: 0, y: 0 })?;
    x.sync()
}

/// 临时键码 → 最近一次敲击时刻
static USED: LazyLock<Mutex<HashMap<u8, Instant>>> = LazyLock::new(Default::default);
/// 改掉一个刚敲过的键码之前，给目标程序留出处理旧按键的时间
const REUSE_AFTER: Duration = Duration::from_millis(150);

/// 整串 Unicode 输入：键盘布局里没有的字符（中文等）映射到空闲键码。
/// 映射保留到键码被回收时才改写，处理慢的程序不会读到“已撤销”的映射；重复字符也无需再次等待。
pub fn type_unicode(units: &[u16]) -> R<()> {
    let x = x()?;
    let syms: Vec<u32> = char::decode_utf16(units.iter().copied())
        .map(|c| c.unwrap_or('\u{FFFD}'))
        .filter(|&c| c != '\r')
        .map(|c| match c {
            '\n' => 0xff0d,
            '\t' => 0xff09,
            ' '..='~' => c as u32,
            '\u{a0}'..='\u{ff}' => c as u32,
            _ => 0x0100_0000 + c as u32,
        })
        .collect();
    let mut used = USED.lock().unwrap_or_else(|e| e.into_inner());
    // Caps Lock 会把字母大小写颠倒：打字期间关掉，打完恢复
    let caps = modifier_mask(x) & u16::from(xproto::KeyButMask::LOCK) != 0;
    if caps {
        tap_caps(x)?;
    }
    let typed = type_syms(x, &syms, &mut used);
    if caps {
        tap_caps(x)?;
    }
    typed
}

fn tap_caps(x: &X) -> R<()> {
    let Some(&(code, _)) = keymap(x)?.by_sym.get(&0xffe5) else { return Ok(()) };
    let zero = Point { x: 0, y: 0 };
    fake_all(x, &[(KEY_PRESS, code, zero), (KEY_RELEASE, code, zero)])
}

fn type_syms(x: &X, syms: &[u32], used: &mut HashMap<u8, Instant>) -> R<()> {
    let mut start = 0;
    while start < syms.len() {
        let map = keymap(x)?;
        let shift = map.by_sym.get(&0xffe1).map(|k| k.0);
        // 本批：需要新映射的字符数不能超过“本批自己没有在用”的空闲键码数
        let mut missing: Vec<u32> = Vec::new();
        let mut kept: Vec<u8> = Vec::new();
        let mut end = start;
        while end < syms.len() {
            let s = syms[end];
            match map.by_sym.get(&s) {
                Some(&(code, _)) if map.spare.contains(&code) && !kept.contains(&code) => {
                    if missing.len() + kept.len() + 1 > map.spare.len() {
                        break;
                    }
                    kept.push(code);
                }
                None if !missing.contains(&s) => {
                    if missing.len() + kept.len() + 1 > map.spare.len() {
                        break;
                    }
                    missing.push(s);
                }
                _ => {}
            }
            end += 1;
        }
        if end == start {
            return Err("No free keycode to type this character".into());
        }
        let mut assigned: HashMap<u32, u8> = HashMap::new();
        if !missing.is_empty() {
            // 优先用从没用过的键码，其次回收最久没敲的
            let mut free: Vec<u8> = map.spare.iter().copied().filter(|c| !kept.contains(c)).collect();
            free.sort_by_key(|c| used.get(c).copied());
            free.truncate(missing.len());
            if let Some(wait) = free.iter().filter_map(|c| used.get(c)).max().and_then(|t| REUSE_AFTER.checked_sub(t.elapsed())) {
                sleep(wait);
            }
            let mut owned = x.property32(x.root, OWNED);
            owned.extend(free.iter().map(|&c| u32::from(c)));
            owned.sort_unstable();
            owned.dedup();
            x.conn.change_property32(xproto::PropMode::REPLACE, x.root, x.atom(OWNED), xproto::AtomEnum::CARDINAL, &owned).map_err(err)?;
            for (&s, &code) in missing.iter().zip(&free) {
                let row: Vec<u32> = (0..map.per_code).map(|i| if i < 2 { s } else { 0 }).collect();
                x.conn.change_keyboard_mapping(1, code, map.per_code, &row).map_err(err)?;
                assigned.insert(s, code);
            }
            x.sync()?;
            forget_keymap();
            // 等目标程序处理 MappingNotify 后再按键，否则会读到旧映射
            sleep(Duration::from_millis(40));
        }
        let zero = Point { x: 0, y: 0 };
        let mut events = Vec::with_capacity((end - start) * 4);
        let mut touched = Vec::new();
        for s in &syms[start..end] {
            let (code, shifted) = match assigned.get(s) {
                Some(&code) => (code, false),
                None => *map.by_sym.get(s).ok_or("Keyboard mapping changed while typing")?,
            };
            if map.spare.contains(&code) {
                touched.push(code);
            }
            let hold = shift.filter(|_| shifted);
            events.extend(hold.map(|sh| (KEY_PRESS, sh, zero)));
            events.extend([(KEY_PRESS, code, zero), (KEY_RELEASE, code, zero)]);
            events.extend(hold.map(|sh| (KEY_RELEASE, sh, zero)));
        }
        fake_all(x, &events)?;
        let now = Instant::now();
        used.extend(touched.into_iter().map(|c| (c, now)));
        start = end;
    }
    Ok(())
}

// ── 剪贴板：Linux 版直接用 XTEST 逐字输入，不经过剪贴板（不覆盖用户内容） ──
pub fn clipboard_save() -> Vec<(u32, Vec<u8>)> {
    Vec::new()
}
pub fn clipboard_restore(_items: &[(u32, Vec<u8>)]) -> R<()> {
    Ok(())
}
pub fn clipboard_set_text(_text: &str) -> R<()> {
    Err("Clipboard paste is not used on Linux".into())
}

// ── 窗口（EWMH） ──
#[derive(Clone, Debug)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    pub pid: u32,
    pub rect: Rect,
    pub minimized: bool,
}

#[derive(Clone, Copy)]
pub struct Hwnd(u32);

pub fn hwnd(h: isize) -> Hwnd {
    Hwnd(h as u32)
}

pub fn describe(h: Hwnd) -> Window {
    let mut w = Window { handle: h.0 as isize, title: String::new(), pid: 0, rect: Rect::new(0, 0, 0, 0), minimized: false };
    let Ok(x) = x() else { return w };
    if h.0 == 0 {
        return w;
    }
    w.title = x.text_property(h.0, x.atom("_NET_WM_NAME"));
    if w.title.is_empty() {
        w.title = x.text_property(h.0, u32::from(xproto::AtomEnum::WM_NAME));
    }
    w.pid = x.property32(h.0, "_NET_WM_PID").first().copied().unwrap_or(0);
    if let Some(g) = x.conn.get_geometry(h.0).ok().and_then(|c| c.reply().ok())
        && let Some(t) = x.conn.translate_coordinates(h.0, x.root, 0, 0).ok().and_then(|c| c.reply().ok())
    {
        w.rect = Rect::new(t.dst_x as i32, t.dst_y as i32, g.width as i32, g.height as i32);
    }
    w.minimized = x.property32(h.0, "_NET_WM_STATE").contains(&x.atom("_NET_WM_STATE_HIDDEN"));
    w
}

/// 客户窗口，按从上到下的叠放顺序
pub fn windows_list() -> Vec<Window> {
    let Ok(x) = x() else { return Vec::new() };
    let mut ids = x.property32(x.root, "_NET_CLIENT_LIST_STACKING");
    if ids.is_empty() {
        // 没有窗口管理器：直接枚举可见的顶层窗口
        ids = x.conn.query_tree(x.root).ok().and_then(|c| c.reply().ok()).map(|t| t.children).unwrap_or_default();
        ids.retain(|&w| x.conn.get_window_attributes(w).ok().and_then(|c| c.reply().ok()).is_some_and(|a| a.map_state == xproto::MapState::VIEWABLE && !a.override_redirect));
    }
    ids.iter().rev().map(|&w| describe(Hwnd(w))).filter(|w| !w.title.is_empty()).collect()
}

/// 包含 `w` 的根窗口直接子窗口（窗口管理器的边框）
fn frame_of(x: &X, mut w: u32) -> u32 {
    for _ in 0..16 {
        match x.conn.query_tree(w).ok().and_then(|c| c.reply().ok()) {
            Some(t) if t.parent != x.root && t.parent != 0 => w = t.parent,
            _ => break,
        }
    }
    w
}

pub fn foreground() -> Window {
    let Ok(x) = x() else { return describe(Hwnd(0)) };
    let mut w = x.property32(x.root, "_NET_ACTIVE_WINDOW").first().copied().unwrap_or(0);
    if w == 0 {
        w = x.conn.get_input_focus().ok().and_then(|c| c.reply().ok()).map_or(0, |r| r.focus);
        w = if w <= 1 || w == x.root { 0 } else { frame_of(x, w) };
    }
    describe(Hwnd(w))
}

pub fn root_window_at(p: Point) -> isize {
    let Ok(x) = x() else { return 0 };
    let Some(child) = x.conn.translate_coordinates(x.root, x.root, p.x as i16, p.y as i16).ok().and_then(|c| c.reply().ok()).map(|r| r.child).filter(|&c| c != 0) else { return 0 };
    x.property32(x.root, "_NET_CLIENT_LIST_STACKING").iter().rev().find(|&&w| frame_of(x, w) == child).map_or(child as isize, |&w| w as isize)
}

pub fn focus(h: isize) -> bool {
    let Ok(x) = x() else { return false };
    let w = h as u32;
    if w == 0 {
        return false;
    }
    let _ = x.conn.map_window(w);
    let _ = x.client_message(w, "_NET_ACTIVE_WINDOW", [2, 0, 0, 0, 0]);
    let _ = x.conn.configure_window(w, &xproto::ConfigureWindowAux::new().stack_mode(xproto::StackMode::ABOVE));
    let has_wm = !x.property32(x.root, "_NET_SUPPORTING_WM_CHECK").is_empty();
    if !has_wm {
        let _ = x.conn.set_input_focus(xproto::InputFocus::PARENT, w, x11rb::CURRENT_TIME);
    }
    x.sync().is_ok()
}

pub fn process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    std::fs::read_to_string(format!("/proc/{pid}/comm")).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub const SW_MINIMIZE: u32 = 6;
pub const SW_RESTORE: u32 = 9;
pub const SW_MAXIMIZE: u32 = 3;
pub const SWP_NOACTIVATE: u32 = 0x10;
pub const SWP_SHOWWINDOW: u32 = 0x40;

pub fn is_zoomed(h: isize) -> bool {
    x().is_ok_and(|x| x.property32(h as u32, "_NET_WM_STATE").contains(&x.atom("_NET_WM_STATE_MAXIMIZED_VERT")))
}

pub fn show(h: isize, command: u32) {
    let Ok(x) = x() else { return };
    let w = h as u32;
    let maximize = [x.atom("_NET_WM_STATE_MAXIMIZED_VERT"), x.atom("_NET_WM_STATE_MAXIMIZED_HORZ")];
    let _ = match command {
        SW_MINIMIZE => x.client_message(w, "WM_CHANGE_STATE", [3, 0, 0, 0, 0]),
        SW_MAXIMIZE => x.client_message(w, "_NET_WM_STATE", [1, maximize[0], maximize[1], 2, 0]),
        _ => x.client_message(w, "_NET_WM_STATE", [0, maximize[0], maximize[1], 2, 0]).map(|_| {
            focus(h);
        }),
    };
}

pub fn place_window(h: isize, topmost: bool, r: Rect, _flags: u32) {
    let Ok(x) = x() else { return };
    let w = h as u32;
    let _ = x.conn.configure_window(w, &xproto::ConfigureWindowAux::new().x(r.x).y(r.y).width(r.w.max(1) as u32).height(r.h.max(1) as u32));
    let _ = x.client_message(w, "_NET_WM_STATE", [u32::from(topmost), x.atom("_NET_WM_STATE_ABOVE"), 0, 2, 0]);
}

pub fn work_area() -> Rect {
    let area = x().map(|x| x.property32(x.root, "_NET_WORKAREA")).unwrap_or_default();
    match area[..] {
        [ax, ay, w, h, ..] if w > 0 && h > 0 => Rect::new(ax as i32, ay as i32, w as i32, h as i32),
        _ => screen(),
    }
}

/// 是否运行在 WSL 里（界面用 Windows 浏览器打开）
pub fn is_wsl() -> bool {
    std::fs::read_to_string("/proc/version").is_ok_and(|v| v.to_ascii_lowercase().contains("microsoft"))
}

pub fn which(program: &str) -> Option<std::path::PathBuf> {
    if program.contains('/') {
        return Some(program.into()).filter(|p: &std::path::PathBuf| p.is_file());
    }
    std::env::var_os("PATH").and_then(|path| std::env::split_paths(&path).map(|d| d.join(program)).find(|p| p.is_file()))
}

/// 把命令作为独立进程启动，后台回收，不产生僵尸进程
pub fn spawn_detached(program: &str, args: &[&str]) -> R<()> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("Could not start '{program}': {e}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

/// Windows 版的常用程序名 → Linux 上的候选程序
fn aliases(name: &str) -> &'static [&'static str] {
    match name {
        "notepad" => &["mousepad", "gnome-text-editor", "gedit", "kate", "xed", "leafpad"],
        "calc" => &["galculator", "gnome-calculator", "kcalc", "qalculate-gtk", "xcalc"],
        "msedge" | "edge" | "chrome" | "browser" => &["firefox-esr", "firefox", "chromium", "chromium-browser", "google-chrome", "microsoft-edge"],
        "explorer" => &["thunar", "nautilus", "dolphin", "pcmanfm"],
        "mspaint" => &["pinta", "kolourpaint", "drawing", "gimp"],
        "taskmgr" => &["xfce4-taskmanager", "gnome-system-monitor", "plasma-systemmonitor"],
        "control" | "ms-settings:" => &["xfce4-settings-manager", "gnome-control-center", "systemsettings"],
        "ms-screenclip:" => &["xfce4-screenshooter", "gnome-screenshot", "spectacle"],
        "cmd" | "powershell" | "terminal" => &["xfce4-terminal", "gnome-terminal", "konsole", "xterm"],
        _ => &[],
    }
}

pub fn shell_open(target: &str, args: &str) -> R<()> {
    let extra: Vec<&str> = args.split_whitespace().collect();
    let lower = target.trim().to_ascii_lowercase();
    let lower = lower.trim_end_matches(".exe");
    let home = std::env::var("HOME").unwrap_or_default();
    let url = |u: &str| {
        let browser = std::env::var("BROWSER").ok().filter(|b| which(b).is_some());
        let program = browser.or_else(|| aliases("browser").iter().find(|p| which(p).is_some()).map(|p| p.to_string()));
        match program {
            Some(p) => spawn_detached(&p, &[u]),
            None => spawn_detached("xdg-open", &[u]),
        }
    };
    if target.contains("://") || lower.starts_with("www.") {
        return url(target);
    }
    if let Some(folder) = lower.strip_prefix("shell:") {
        let dir = if folder == "downloads" { format!("{home}/Downloads") } else { format!("{home}/.local/share/Trash/files") };
        return spawn_detached("xdg-open", &[&dir]);
    }
    if let Some(found) = aliases(lower).iter().find(|p| which(p).is_some()) {
        return spawn_detached(found, &extra);
    }
    if which(target).is_some() {
        return spawn_detached(target, &extra);
    }
    if std::path::Path::new(target).exists() {
        return spawn_detached("xdg-open", &[target]);
    }
    Err(format!("Could not start '{target}': no such program (install it with apt, or give the full command name)"))
}

pub fn message_box(text: &str) {
    eprintln!("{text}");
}

// ── 密钥：Linux 没有 DPAPI，配置文件权限设为 0600（仅本人可读） ──
pub fn protect_secret(text: &str) -> R<String> {
    Ok(text.bytes().map(|b| format!("{b:02x}")).collect())
}

pub fn unprotect_secret(hex: &str) -> R<String> {
    let bytes: Option<Vec<u8>> = hex.trim().as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    String::from_utf8(bytes.ok_or("Bad secret")?).map_err(|_| "Bad secret".into())
}

pub fn local_time(kind: &str) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = now.as_secs() as libc::time_t;
    let mut t: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&secs, &mut t);
    }
    let (y, mo, d, h, mi, s) = (t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec);
    let weekday = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][t.tm_wday as usize % 7];
    match kind {
        "clock" => format!("{h:02}:{mi:02}:{s:02}"),
        "file" => format!("{y}{mo:02}{d:02}-{h:02}{mi:02}{s:02}-{:03}", now.subsec_millis()),
        "history" => format!("{mo:02}-{d:02} {h:02}:{mi:02}"),
        "iso" => format!("{y}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}"),
        _ => format!("{y}-{mo:02}-{d:02} {h:02}:{mi:02} {weekday}"),
    }
}

/// 点击处的蓝色光圈
pub fn pulse(p: Point) {
    crate::overlay::pulse(p);
}

/// 需要 X 服务器与 xterm：`DISPLAY=:99 cargo test --release -p nimbus -- --ignored --test-threads=1`
#[cfg(test)]
mod desktop_tests {
    use super::*;

    #[test]
    #[ignore]
    fn shared_memory_capture_equals_get_image() {
        let x = x().unwrap();
        let s = screen();
        for r in [s, Rect::new(7, 11, 333, 221), Rect::new(s.w - 40, s.h - 30, 40, 30)] {
            let mut shared = Vec::new();
            assert!(capture_shm(x, r, |d| shared = d.to_vec()), "MIT-SHM unavailable");
            let plain = x.conn.get_image(xproto::ImageFormat::Z_PIXMAP, x.root, r.x as i16, r.y as i16, r.w as u16, r.h as u16, !0).unwrap().reply().unwrap().data;
            assert!(shared.chunks(4).map(|p| &p[..3]).eq(plain.chunks(4).map(|p| &p[..3])), "{r:?}");
        }
        // 同一个 `capture`，只切换取像素的方式
        for (label, off) in [("MIT-SHM", false), ("GetImage", true)] {
            if off {
                unsafe { std::env::set_var("NIMBUS_NO_SHM", "1") };
            }
            let t = Instant::now();
            for _ in 0..200 {
                std::hint::black_box(capture(s).unwrap());
            }
            println!("capture {}x{} via {label}: {:?} per frame", s.w, s.h, t.elapsed() / 200);
        }
        unsafe { std::env::remove_var("NIMBUS_NO_SHM") };
    }

    /// 真实程序端到端：xterm 里的 `cat` 收到的字节必须与输入逐字一致
    #[test]
    #[ignore]
    fn typed_text_arrives_exactly_in_a_real_program() {
        let file = std::env::temp_dir().join(format!("nimbus-typed-{}", std::process::id()));
        let mut term = std::process::Command::new("xterm").args(["-u8", "-title", "nimbus-typing", "-geometry", "100x30+0+0", "-e", "sh", "-c", &format!("cat > '{}'", file.display())]).env("LC_ALL", "C.UTF-8").spawn().expect("xterm");
        sleep(Duration::from_millis(1200));
        let window = windows_list().into_iter().find(|w| w.title.contains("nimbus-typing")).expect("xterm window");
        focus(window.handle);
        place_cursor(window.rect.center()).unwrap();
        sleep(Duration::from_millis(200));
        // 字符种类多于一批，重复出现，含大小写、符号、中文、表情
        let many: String = (0..150).map(|i| char::from_u32(0x4E00 + i * 7).unwrap()).collect();
        let lines = ["Hello World! ~@#$%^&*()_+{}|:\"<>?", "中文输入测试：删除、发送、支付。1284×37 ≠ é ß € 😀", &many, "中文输入测试 again AbC", "Caps Lock ON: MiXed 大小写"];
        for (i, line) in lines.iter().enumerate() {
            let caps = i == lines.len() - 1;
            if caps {
                tap_caps(x().unwrap()).unwrap();
            }
            let units: Vec<u16> = format!("{line}\n").encode_utf16().collect();
            for chunk in units.chunks(12) {
                // 与工具层一样不拆开代理对
                type_unicode(chunk).unwrap();
            }
            if caps {
                assert!(modifier_mask(x().unwrap()) & u16::from(xproto::KeyButMask::LOCK) != 0, "Caps Lock must be restored");
                tap_caps(x().unwrap()).unwrap();
            }
        }
        key(0x11, false, false).unwrap();
        assert!(modifiers_down());
        key(0x11, true, false).unwrap();
        assert!(!modifiers_down());
        key(0x44, false, false).ok();
        sleep(Duration::from_millis(100));
        key(0x44, true, false).ok();
        key(0x11, false, false).unwrap();
        key(0x44, false, false).unwrap();
        key(0x44, true, false).unwrap();
        key(0x11, true, false).unwrap();
        sleep(Duration::from_millis(800));
        let got = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = term.kill();
        let _ = std::fs::remove_file(&file);
        let got: Vec<&str> = got.lines().collect();
        assert_eq!(&got[..lines.len()], &lines[..]);
    }
}
