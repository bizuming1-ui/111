//! Win32：DPI、截图、输入、剪贴板、窗口、进程、DPAPI。
use nimbus_core::geom::{Point, Rect, px_to_absolute};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR, w};

pub type R<T> = Result<T, String>;

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn init() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        windows::Win32::Media::timeBeginPeriod(1);
    }
    full_speed();
    crate::gpu::register();
}

/// Windows 会对没有可见窗口的后台进程降频（EcoQoS），Windows 11 还会忽略它的 1 ms 计时精度，
/// 让 2 ms、7 ms 的等待变成约 16 ms。任务运行时本程序正是这种进程，所以明确退出节流。
/// Windows 10 不认识 IGNORE_TIMER_RESOLUTION 位，会让整个调用失败，因此失败后只关降频再试一次。
fn full_speed() {
    use windows::Win32::System::Threading::*;
    for mask in [PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED] {
        let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: mask, StateMask: 0 };
        // 旧系统不支持时忽略
        let done = unsafe { SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, &state as *const _ as *const _, size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32) };
        if done.is_ok() {
            break;
        }
    }
    // 与前台应用抢占时优先调度本程序的短促任务（点击节拍、流解析）
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), ABOVE_NORMAL_PRIORITY_CLASS);
    }
}

/// 任务执行期间阻止睡眠与熄屏（类似 macOS 的电源断言）。
pub fn keep_awake(on: bool) {
    use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    unsafe {
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
}

/// 主屏（与原版一致）。
static NORM_SPACE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 当前模型坐标空间（任务开始时按设置切换；默认原图像素 W×H）。
pub fn space() -> nimbus_core::space::Space {
    use nimbus_core::space::Space;
    if NORM_SPACE.load(std::sync::atomic::Ordering::Relaxed) { Space::Norm } else { Space::Pixel }
}

pub fn set_space(s: nimbus_core::space::Space) {
    NORM_SPACE.store(s == nimbus_core::space::Space::Norm, std::sync::atomic::Ordering::Relaxed);
}

pub fn screen() -> Rect {
    unsafe { Rect::new(0, 0, GetSystemMetrics(SM_CXSCREEN).max(1), GetSystemMetrics(SM_CYSCREEN).max(1)) }
}

fn virtual_screen() -> Rect {
    unsafe {
        Rect::new(GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1), GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1))
    }
}

#[derive(Clone)]
pub struct Frame {
    pub w: i32,
    pub h: i32,
    /// 共享像素：复制一帧不再复制整屏内存，改写时才真正复制
    pub bgra: std::sync::Arc<Vec<u8>>,
}

/// 可复用的抓图缓冲（内存 DC + DIB）。每次新建整屏 DIB 都要重新分配并缺页几千次。
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *const u8,
    w: i32,
    h: i32,
}

// 同一时刻只被一个线程持有（从池里取出后独占）。
unsafe impl Send for Surface {}

impl Surface {
    fn new(screen: HDC, w: i32, h: i32) -> R<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        unsafe {
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0).map_err(|e| format!("Screen capture failed: {e}"))?;
            let dc = CreateCompatibleDC(Some(screen));
            let old = SelectObject(dc, bmp.into());
            Ok(Surface { dc, bmp, old, bits: bits as *const u8, w, h })
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

static SURFACES: std::sync::Mutex<Vec<Surface>> = std::sync::Mutex::new(Vec::new());
/// 主线程、录像线程、实时画面线程各一块就够。
const POOL: usize = 3;

/// 按原始分辨率截取区域。
pub fn capture(r: Rect) -> R<Frame> {
    if r.w <= 0 || r.h <= 0 {
        return Err("Capture region is empty".into());
    }
    unsafe {
        let screen = GetDC(None);
        // 只缓存整屏大小；小区域（放大、复核裁图）用完即释放
        let full = self::screen();
        let cacheable = (r.w, r.h) == (full.w, full.h);
        let pooled = cacheable
            .then(|| {
                let mut pool = SURFACES.lock().unwrap_or_else(|e| e.into_inner());
                pool.retain(|s| (s.w, s.h) == (full.w, full.h));
                pool.pop()
            })
            .flatten();
        let result = pooled.map_or_else(|| Surface::new(screen, r.w, r.h), Ok).and_then(|s| {
            BitBlt(s.dc, 0, 0, r.w, r.h, Some(screen), r.x, r.y, SRCCOPY | CAPTUREBLT).map_err(|e| format!("Screen capture failed: {e}"))?;
            let _ = GdiFlush();
            let frame = Frame { w: r.w, h: r.h, bgra: std::slice::from_raw_parts(s.bits, (r.w * r.h * 4) as usize).to_vec().into() };
            if cacheable {
                let mut pool = SURFACES.lock().unwrap_or_else(|e| e.into_inner());
                if pool.len() < POOL {
                    pool.push(s);
                }
            }
            Ok(frame)
        });
        ReleaseDC(None, screen);
        result
    }
}

/// 在位图外侧画刻度与文字（放大图的全屏坐标尺）。
pub fn draw_labels(frame: &mut Frame, labels: &[(i32, i32, String)], lines: &[(i32, i32, i32, i32)]) {
    unsafe {
        let mem = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: frame.w, biHeight: -frame.h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        if let Ok(bmp) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, frame.bgra.len());
            dst.copy_from_slice(&frame.bgra);
            let old = SelectObject(mem, bmp.into());
            SetBkMode(mem, TRANSPARENT);
            SetTextColor(mem, COLORREF(0x00FF_FFFF));
            for (x, y, text) in labels {
                let t: Vec<u16> = text.encode_utf16().collect();
                let _ = TextOutW(mem, *x, *y, &t);
            }
            let pen = CreatePen(PS_SOLID, 1, COLORREF(0x000A_D6FF));
            let previous = SelectObject(mem, pen.into());
            for (x1, y1, x2, y2) in lines {
                let _ = MoveToEx(mem, *x1, *y1, None);
                let _ = LineTo(mem, *x2, *y2);
            }
            SelectObject(mem, previous);
            let _ = DeleteObject(pen.into());
            let _ = GdiFlush();
            std::sync::Arc::make_mut(&mut frame.bgra).copy_from_slice(dst);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(mem);
    }
}

// ── 输入 ──
fn send(inputs: &[INPUT]) -> R<()> {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        let code = unsafe { GetLastError().0 };
        Err(format!("Input blocked by Windows: SendInput inserted {sent} of {} events (Win32 error {code}); the target may be running as administrator or the desktop is locked", inputs.len()))
    }
}

fn mouse_input(flags: MOUSE_EVENT_FLAGS, data: i32, dx: i32, dy: i32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }
}

pub fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) -> R<()> {
    send(&[mouse_input(flags, data, 0, 0)])
}

/// 移动与按键放进同一次 `SendInput`：系统保证中间插不进别的鼠标事件，按下/抬起一定落在 `p`。
pub fn button_at(p: Point, flags: MOUSE_EVENT_FLAGS) -> R<()> {
    let v = virtual_screen();
    let to = mouse_input(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, 0, px_to_absolute(p.x, v.x, v.w), px_to_absolute(p.y, v.y, v.h));
    send(&[to, mouse_input(flags, 0, 0, 0)])
}

/// 逻辑按键 → (按下, 抬起)。系统设置了“左右键互换”时，注入的是实体键，需要反过来。
pub fn button_flags(button: &str) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    match button {
        "middle" => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        b if (b == "right") != swapped => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    }
}

/// 系统把两次单击认成双击的范围（像素）。
pub fn double_click_box() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXDOUBLECLK).max(4), GetSystemMetrics(SM_CYDOUBLECLK).max(4)) }
}

fn elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut info = TOKEN_ELEVATION::default();
        let mut size = 0;
        let read = GetTokenInformation(token, TokenElevation, Some(std::ptr::from_mut(&mut info).cast()), size_of::<TOKEN_ELEVATION>() as u32, &mut size);
        let _ = CloseHandle(token);
        read.ok()?;
        Some(info.TokenIsElevated != 0)
    }
}

/// 目标以管理员身份运行而本程序不是：Windows 会静默丢弃输入（`SendInput` 仍返回成功）。
pub fn blocks_input(h: isize) -> bool {
    if h == 0 || elevated(unsafe { GetCurrentProcess() }) != Some(false) {
        return false;
    }
    let pid = describe(hwnd(h)).pid;
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut token = HANDLE::default();
        // 普通进程打不开高权限进程的令牌
        let denied = match OpenProcessToken(process, TOKEN_QUERY, &mut token) {
            Ok(()) => {
                let _ = CloseHandle(token);
                false
            }
            Err(e) => e.code() == E_ACCESSDENIED,
        };
        let high = denied || elevated(process) == Some(true);
        let _ = CloseHandle(process);
        high
    }
}

pub fn move_absolute(p: Point) -> R<()> {
    let v = virtual_screen();
    send(&[mouse_input(MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK, 0, px_to_absolute(p.x, v.x, v.w), px_to_absolute(p.y, v.y, v.h))])
}

pub fn cursor() -> Point {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    Point { x: p.x, y: p.y }
}

/// 移到精确像素并核实：SetCursorPos 为主，偏差时再用绝对坐标事件纠正。
pub fn place_cursor(p: Point) -> R<()> {
    unsafe { SetCursorPos(p.x, p.y).map_err(|_| "Cannot move the cursor: the desktop is locked or not accessible".to_string())? };
    for _ in 0..3 {
        if cursor() == p {
            return Ok(());
        }
        move_absolute(p)?;
        sleep(Duration::from_millis(2));
    }
    let at = cursor();
    if (at.x - p.x).abs() <= 1 && (at.y - p.y).abs() <= 1 { Ok(()) } else { Err(format!("Cursor could not reach ({}, {}); it is at ({}, {}). Another program may be holding the mouse", p.x, p.y, at.x, at.y)) }
}

/// 最小急动度轨迹（与原版一致），终点精确到像素；末尾补一个移动事件，让悬停状态就绪。
pub fn glide(to: Point, duration_ms: u64, dragging: bool) -> R<()> {
    let from = cursor();
    let (dx, dy) = ((to.x - from.x) as f64, (to.y - from.y) as f64);
    let length = (dx * dx + dy * dy).sqrt();
    let arc = if !dragging && length > 400.0 { (length * 0.025).min(24.0) } else { 0.0 };
    let (ax, ay) = if arc > 0.0 { (-dy / length * arc, dx / length * arc) } else { (0.0, 0.0) };
    let start = Instant::now();
    loop {
        if duration_ms == 0 {
            break;
        }
        let t = start.elapsed().as_secs_f64() * 1000.0 / duration_ms as f64;
        if t >= 1.0 {
            break;
        }
        let e = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let bend = (std::f64::consts::PI * e).sin();
        let p = Point { x: (from.x as f64 + dx * e + ax * bend).round() as i32, y: (from.y as f64 + dy * e + ay * bend).round() as i32 };
        if dragging {
            move_absolute(p)?;
        } else {
            unsafe {
                let _ = SetCursorPos(p.x, p.y);
            }
        }
        sleep(Duration::from_millis(7));
    }
    if dragging {
        move_absolute(to)?;
    }
    place_cursor(to)?;
    move_absolute(to)
}

/// Shift / Ctrl / Alt / Win 是否有任何一个按着
pub fn modifiers_down() -> bool {
    [0x10, 0x11, 0x12, 0x5B].iter().any(|&k| key_down(k))
}

pub fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

pub fn key(vk: u16, up: bool, extended: bool) -> R<()> {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    send(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: 0 } } }])
}

/// 整串文字一次提交。
pub fn type_unicode(units: &[u16]) -> R<()> {
    let mut batch = Vec::with_capacity(units.len() * 2);
    for &u in units {
        for flags in [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP] {
            batch.push(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: u, dwFlags: flags, time: 0, dwExtraInfo: 0 } } });
        }
    }
    send(&batch)
}

// ── 剪贴板 ──
fn open_clipboard() -> R<()> {
    for _ in 0..20 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(15));
    }
    Err("Clipboard is busy".into())
}

unsafe fn set_global(format: u32, bytes: &[u8]) -> R<()> {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).map_err(|e| e.to_string())?;
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            return Err("Clipboard memory lock failed".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(h);
        SetClipboardData(format, Some(HANDLE(h.0))).map_err(|e| e.to_string())?;
        Ok(())
    }
}

/// 保存所有基于内存块的剪贴板格式。
pub fn clipboard_save() -> Vec<(u32, Vec<u8>)> {
    let mut saved = Vec::new();
    if open_clipboard().is_err() {
        return saved;
    }
    unsafe {
        let mut format = 0;
        loop {
            format = EnumClipboardFormats(format);
            if format == 0 {
                break;
            }
            // GDI 句柄类格式（位图、调色板、元文件）不是内存块
            if matches!(format, 2 | 3 | 9 | 14 | 0x80 | 0x82 | 0x8E) {
                continue;
            }
            if let Ok(h) = GetClipboardData(format) {
                let g = HGLOBAL(h.0);
                let size = GlobalSize(g);
                let p = GlobalLock(g) as *const u8;
                if !p.is_null() && size > 0 && size < 64 << 20 {
                    saved.push((format, std::slice::from_raw_parts(p, size).to_vec()));
                    let _ = GlobalUnlock(g);
                }
            }
        }
        let _ = CloseClipboard();
    }
    saved
}

pub fn clipboard_restore(items: &[(u32, Vec<u8>)]) -> R<()> {
    open_clipboard()?;
    let mut result = Ok(());
    unsafe {
        let _ = EmptyClipboard();
        for (format, bytes) in items {
            if let Err(e) = set_global(*format, bytes) {
                result = Err(e);
            }
        }
        let _ = CloseClipboard();
    }
    result
}

pub fn clipboard_set_text(text: &str) -> R<()> {
    let bytes: Vec<u8> = wide(&text.replace('\n', "\r\n")).iter().flat_map(|u| u.to_le_bytes()).collect();
    open_clipboard()?;
    unsafe {
        let _ = EmptyClipboard();
        let r = set_global(13, &bytes);
        let _ = CloseClipboard();
        r
    }
}

// ── 窗口 ──
#[derive(Clone, Debug)]
pub struct Window {
    pub handle: isize,
    pub title: String,
    pub pid: u32,
    pub rect: Rect,
    pub minimized: bool,
}

pub fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

pub fn describe(h: HWND) -> Window {
    unsafe {
        let mut buf = [0u16; 512];
        let n = GetWindowTextW(h, &mut buf).max(0) as usize;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        Window { handle: h.0 as isize, title: String::from_utf16_lossy(&buf[..n]), pid, rect: Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top), minimized: IsIconic(h).as_bool() }
    }
}

pub fn foreground() -> Window {
    describe(unsafe { GetForegroundWindow() })
}

/// 可见、有标题、非工具窗口、未被 DWM 隐藏，按 Z 序。
pub fn windows_list() -> Vec<Window> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(l.0 as *mut Vec<Window>);
            if IsWindowVisible(h).as_bool() && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0 {
                let mut cloaked = 0u32;
                let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
                let w = describe(h);
                if cloaked == 0 && !w.title.is_empty() && w.title != "Program Manager" {
                    list.push(w);
                }
            }
            true.into()
        }
    }
    let mut list: Vec<Window> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut list as *mut _ as isize));
    }
    list
}

pub fn root_window_at(p: Point) -> isize {
    unsafe {
        let h = WindowFromPoint(POINT { x: p.x, y: p.y });
        if h.0.is_null() { 0 } else { GetAncestor(h, GA_ROOT).0 as isize }
    }
}

pub fn focus(h: isize) -> bool {
    let h = hwnd(h);
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let current = GetCurrentThreadId();
        let target = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let attached = target != current && AttachThreadInput(current, target, true).as_bool();
        let _ = BringWindowToTop(h);
        let ok = SetForegroundWindow(h).as_bool();
        if attached {
            let _ = AttachThreadInput(current, target, false);
        }
        ok
    }
}

pub fn process_name(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let file = path.rsplit('\\').next().unwrap_or("").to_string();
        file.strip_suffix(".exe").map(String::from).unwrap_or(file)
    }
}

pub fn is_zoomed(h: isize) -> bool {
    unsafe { IsZoomed(hwnd(h)).as_bool() }
}

pub fn show(h: isize, command: SHOW_WINDOW_CMD) {
    unsafe {
        let _ = ShowWindow(hwnd(h), command);
    }
}

pub fn place_window(h: isize, topmost: bool, r: Rect, flags: SET_WINDOW_POS_FLAGS) {
    unsafe {
        let after = if topmost { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let _ = SetWindowPos(hwnd(h), Some(after), r.x, r.y, r.w, r.h, flags);
    }
}

pub fn work_area() -> Rect {
    let mut r = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut r as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
    }
    if r.right <= r.left { screen() } else { Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top) }
}

/// 用系统外壳打开程序、网址、ms-settings: 等。
pub fn shell_open(target: &str, args: &str) -> R<()> {
    let (t, a) = (wide(target), wide(args));
    let code = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(t.as_ptr()), if args.is_empty() { PCWSTR::null() } else { PCWSTR(a.as_ptr()) }, PCWSTR::null(), SW_SHOWNORMAL) }.0 as isize;
    if code > 32 { Ok(()) } else { Err(format!("Could not start '{target}' (error {code})")) }
}

pub fn message_box(text: &str) {
    let t = wide(text);
    unsafe {
        MessageBoxW(None, PCWSTR(t.as_ptr()), w!("Nimbus"), MB_ICONERROR);
    }
}

// ── DPAPI：与 PowerShell ConvertFrom-SecureString 同一格式（UTF-16 明文的十六进制密文）──
fn dpapi(data: &[u8], protect: bool) -> R<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let r = if protect { CryptProtectData(&input, PCWSTR::null(), None, None, None, 0, &mut out) } else { CryptUnprotectData(&input, None, None, None, None, 0, &mut out) };
        r.map_err(|e| format!("DPAPI failed: {e}"))?;
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Ok(v)
    }
}

pub fn protect_secret(text: &str) -> R<String> {
    let plain: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    Ok(dpapi(&plain, true)?.iter().map(|b| format!("{b:02x}")).collect())
}

pub fn unprotect_secret(hex: &str) -> R<String> {
    let bytes: Option<Vec<u8>> = hex.trim().as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    let plain = dpapi(&bytes.ok_or("Bad secret")?, false)?;
    Ok(String::from_utf16_lossy(&plain.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()))
}

pub fn double_click_ms() -> u64 {
    unsafe { GetDoubleClickTime() as u64 }
}

pub fn local_time(kind: &str) -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let weekday = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][t.wDayOfWeek as usize % 7];
    match kind {
        "clock" => format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond),
        "file" => format!("{}{:02}{:02}-{:02}{:02}{:02}-{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds),
        "history" => format!("{:02}-{:02} {:02}:{:02}", t.wMonth, t.wDay, t.wHour, t.wMinute),
        "iso" => format!("{}-{:02}-{:02}T{:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond),
        _ => format!("{}-{:02}-{:02} {:02}:{:02} {weekday}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute),
    }
}

/// 点击处的蓝色光圈：鼠标穿透、不抢焦点、不进入截图。无法从截图中排除时不显示。
pub fn pulse(p: Point) {
    use std::sync::mpsc::{Sender, channel};
    static PULSE: std::sync::OnceLock<Sender<Point>> = std::sync::OnceLock::new();
    let tx = PULSE.get_or_init(|| {
        let (tx, rx) = channel::<Point>();
        std::thread::spawn(move || unsafe {
            let class = w!("NimbusPulse");
            let instance = HINSTANCE(windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default().0);
            unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(h, m, w, l) }
            }
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class, hbrBackground: CreateSolidBrush(COLORREF(0x00FF_840A)), ..Default::default() };
            RegisterClassW(&wc);
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            let Ok(h) = CreateWindowExW(ex, class, PCWSTR::null(), WS_POPUP, 0, 0, 36, 36, None, None, Some(instance), None) else { return };
            if SetWindowDisplayAffinity(h, WINDOW_DISPLAY_AFFINITY(0x11)).is_err() {
                return;
            }
            let ring = CreateEllipticRgn(0, 0, 36, 36);
            let hole = CreateEllipticRgn(4, 4, 32, 32);
            CombineRgn(Some(ring), Some(ring), Some(hole), RGN_DIFF);
            let _ = DeleteObject(hole.into());
            SetWindowRgn(h, Some(ring), true);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 215, LWA_ALPHA);
            for p in rx {
                let _ = SetWindowPos(h, Some(HWND_TOPMOST), p.x - 18, p.y - 18, 36, 36, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                let mut msg = MSG::default();
                for _ in 0..16 {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                    sleep(Duration::from_millis(10));
                }
                let _ = ShowWindow(h, SW_HIDE);
            }
        });
        tx
    });
    let _ = tx.send(p);
}
