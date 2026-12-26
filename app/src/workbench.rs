//! Workbench 的 Rust 版：实时画面、屏幕标注、可选终端（ConPTY）。
//! 页面与协议沿用 workbench/web/page.html。用法：nimbus workbench [--terminal] [--no-window]
use crate::win::{self, R, wide};
use crate::{server, vision};
use nimbus_core::ws;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::windows::io::FromRawHandle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Console::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR, w};

const RING: usize = 256 * 1024;

struct Context {
    token: String,
    authority: String,
    terminal: bool,
    pty: Mutex<Option<Arc<Pty>>>,
}

pub fn run(args: &[String]) -> R<()> {
    let has = |n: &str| args.iter().any(|a| a.eq_ignore_ascii_case(n));
    let port = args.iter().position(|a| a == "--port").and_then(|i| args.get(i + 1)).and_then(|p| p.parse().ok()).unwrap_or(0);
    let (listener, port) = server::bind(port)?;
    let token = std::env::var("NIMBUS_WB_TOKEN").ok().filter(|t| t.len() >= 32).unwrap_or_else(crate::token);
    // 终端里的子进程不能继承令牌
    unsafe {
        std::env::remove_var("NIMBUS_WB_TOKEN");
    }
    let context = Arc::new(Context { token: token.clone(), authority: format!("127.0.0.1:{port}"), terminal: has("--terminal"), pty: Mutex::new(None) });
    start_overlays();
    let c = context.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let c = c.clone();
            std::thread::spawn(move || handle(stream, &c));
        }
    });
    let url = format!("http://127.0.0.1:{port}/#t={token}");
    let _ = std::fs::write(crate::data_dir().join("workbench.url"), &url);
    if !has("--no-window") && let Some(exe) = crate::find_browser() {
        let profile = crate::data_dir().join("workbench-browser");
        let mut child = std::process::Command::new(exe)
            .current_dir(crate::data_dir())
            .args([format!("--app={url}"), format!("--user-data-dir={}", profile.display()), "--no-first-run".into(), "--no-default-browser-check".into(), "--disable-background-mode".into()])
            .spawn()
            .map_err(|e| e.to_string())?;
        let _ = child.wait();
    } else {
        println!("Workbench: {url}");
        if !has("--no-window") {
            win::shell_open(&url, "")?;
        }
        loop {
            std::thread::park();
        }
    }
    if let Some(p) = context.pty.lock().unwrap().take() {
        p.close();
    }
    Ok(())
}

fn respond(s: &mut TcpStream, status: u16, kind: &str, body: &[u8]) {
    let head = format!("HTTP/1.1 {status} OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nConnection: close\r\n\r\n", body.len());
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

fn handle(mut s: TcpStream, context: &Context) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    let mut data = Vec::new();
    let mut byte = [0u8; 1];
    while !data.ends_with(b"\r\n\r\n") && data.len() < 16384 {
        if s.read_exact(&mut byte).is_err() {
            return;
        }
        data.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&data);
    let path = head.split(' ').nth(1).unwrap_or("").split('?').next().unwrap_or("").to_string();
    let header = |name: &str| head.lines().filter_map(|l| l.split_once(':')).find(|h| h.0.eq_ignore_ascii_case(name)).map_or("", |h| h.1.trim()).to_string();
    if header("Host") != context.authority {
        return respond(&mut s, 403, "text/plain", b"forbidden");
    }
    if path == "/" {
        return respond(&mut s, 200, "text/html; charset=utf-8", server::asset("workbench/web/page.html").unwrap_or_default());
    }
    if !matches!(path.as_str(), "/ws/video" | "/ws/term" | "/ws/overlay") {
        return respond(&mut s, 404, "text/plain", b"not found");
    }
    let protocol = format!("nimbus.{}", context.token);
    if header("Origin") != format!("http://{}", context.authority) || header("Sec-WebSocket-Protocol") != protocol {
        return respond(&mut s, 403, "text/plain", b"forbidden");
    }
    if path == "/ws/term" && !context.terminal {
        return respond(&mut s, 423, "text/plain", b"terminal disabled");
    }
    let key = header("Sec-WebSocket-Key");
    let upgrade = format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\nSec-WebSocket-Protocol: {protocol}\r\n\r\n", ws::accept_key(&key));
    if key.is_empty() || s.write_all(upgrade.as_bytes()).is_err() {
        return;
    }
    let _ = s.set_read_timeout(None);
    let _ = s.set_write_timeout(Some(Duration::from_secs(15)));
    let Ok(writer) = s.try_clone() else { return };
    let writer = Arc::new(Mutex::new(writer));
    match path.as_str() {
        "/ws/video" => video(s, writer),
        "/ws/overlay" => messages(s, &writer, apply_shape),
        _ => terminal(s, writer, context),
    }
}

fn send(w: &Mutex<TcpStream>, opcode: u8, data: &[u8]) -> bool {
    ws::write_frame(&mut *w.lock().unwrap(), opcode, data).is_ok()
}

/// 读取文本消息（处理分片、ping、关闭），单条上限 64 KB。
fn messages(mut s: TcpStream, w: &Mutex<TcpStream>, mut each: impl FnMut(serde_json::Value)) {
    let mut buffer = Vec::new();
    while let Ok((fin, opcode, payload)) = ws::read_frame(&mut s, 65536) {
        match opcode {
            ws::CLOSE => break,
            ws::PING => {
                send(w, ws::PONG, &payload);
            }
            ws::TEXT | 0 => {
                buffer.extend(payload);
                if buffer.len() > 65536 {
                    break;
                }
                if fin {
                    if let Ok(v) = serde_json::from_slice(&buffer) {
                        each(v);
                    }
                    buffer.clear();
                }
            }
            _ => {}
        }
    }
}

/// 帧格式：[8 字节毫秒时间戳 LE][类型 1=JPEG 2=提示][内容]，约 30 fps，画面不变不发。
fn video(s: TcpStream, w: Arc<Mutex<TcpStream>>) {
    let open = Arc::new(AtomicBool::new(true));
    let (o, writer) = (open.clone(), w.clone());
    std::thread::spawn(move || {
        messages(s, &writer, |_| {});
        o.store(false, Ordering::Relaxed);
    });
    let packet = |kind: u8, body: &[u8]| {
        let mut p = crate::now_ms().to_le_bytes().to_vec();
        p.push(kind);
        p.extend_from_slice(body);
        p
    };
    let mut previous = String::new();
    while open.load(Ordering::Relaxed) {
        let clock = Instant::now();
        let jpeg = vision::grab().and_then(|f| vision::jpeg(&vision::scaled(&f, 3840), 80));
        match jpeg {
            Ok(j) => {
                if j != previous {
                    use base64::Engine;
                    let bytes = base64::engine::general_purpose::STANDARD.decode(&j).unwrap_or_default();
                    if !send(&w, ws::BINARY, &packet(1, &bytes)) {
                        break;
                    }
                    previous = j;
                }
            }
            Err(_) => {
                previous.clear();
                if !send(&w, ws::BINARY, &packet(2, b"Cannot capture the screen (locked, UAC or minimized RDP); resumes automatically")) {
                    break;
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        std::thread::sleep(Duration::from_millis(33).saturating_sub(clock.elapsed()).max(Duration::from_millis(5)));
    }
}

// ── 终端 ──
struct PtyState {
    ring: Vec<u8>,
    sink: Option<Sender<Vec<u8>>>,
    closed: bool,
}

struct Pty {
    console: HPCON,
    input: Mutex<std::fs::File>,
    state: Mutex<PtyState>,
}

// 伪终端句柄可跨线程使用
unsafe impl Send for Pty {}
unsafe impl Sync for Pty {}

impl Pty {
    fn spawn(cols: i16, rows: i16) -> R<Arc<Pty>> {
        let fail = |e: windows::core::Error| format!("Terminal failed: {e}");
        unsafe {
            let (mut in_read, mut in_write, mut out_read, mut out_write) = (HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default());
            CreatePipe(&mut in_read, &mut in_write, None, 0).map_err(fail)?;
            CreatePipe(&mut out_read, &mut out_write, None, 0).map_err(fail)?;
            let console = CreatePseudoConsole(COORD { X: cols, Y: rows }, in_read, out_write, 0).map_err(fail)?;
            let mut size = 0usize;
            let _ = InitializeProcThreadAttributeList(None, 1, None, &mut size);
            let mut storage = vec![0u64; size.div_ceil(8)];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr() as *mut _);
            InitializeProcThreadAttributeList(Some(list), 1, None, &mut size).map_err(fail)?;
            UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize, Some(console.0 as *const _), size_of::<HPCON>(), None, None).map_err(fail)?;
            let mut si = STARTUPINFOEXW::default();
            si.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // 空的标准句柄：子进程不继承本进程被重定向的句柄
            si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            si.lpAttributeList = list;
            const ENGLISH: &str = "[cultureinfo]::DefaultThreadCurrentUICulture = 'en-US'; [cultureinfo]::CurrentUICulture = 'en-US'; $env:DOTNET_CLI_UI_LANGUAGE = 'en'; $env:VSLANG = '1033'";
            let home = wide(&std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into()));
            let mut pi = PROCESS_INFORMATION::default();
            let mut started = Err(String::new());
            for shell in ["pwsh.exe", "powershell.exe"] {
                let mut command = wide(&format!("{shell} -NoLogo -NoExit -Command \"{ENGLISH}\""));
                started = CreateProcessW(None, Some(PWSTR(command.as_mut_ptr())), None, None, false, EXTENDED_STARTUPINFO_PRESENT, None, PCWSTR(home.as_ptr()), &si.StartupInfo, &mut pi).map_err(fail);
                if started.is_ok() {
                    break;
                }
            }
            DeleteProcThreadAttributeList(list);
            let _ = CloseHandle(in_read);
            let _ = CloseHandle(out_write);
            let input = std::fs::File::from_raw_handle(in_write.0);
            let mut output = std::fs::File::from_raw_handle(out_read.0);
            if let Err(e) = started {
                ClosePseudoConsole(console);
                return Err(e);
            }
            let _ = CloseHandle(pi.hThread);
            let pty = Arc::new(Pty { console, input: Mutex::new(input), state: Mutex::new(PtyState { ring: Vec::new(), sink: None, closed: false }) });
            let reader = pty.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                while let Ok(n) = output.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let mut st = reader.state.lock().unwrap();
                    st.ring.extend_from_slice(&buf[..n]);
                    let excess = st.ring.len().saturating_sub(RING);
                    st.ring.drain(..excess);
                    if let Some(sink) = &st.sink {
                        let _ = sink.send(buf[..n].to_vec());
                    }
                }
                reader.state.lock().unwrap().sink = None;
            });
            let waiter = pty.clone();
            let process = pi.hProcess.0 as usize;
            std::thread::spawn(move || {
                let process = HANDLE(process as *mut _);
                WaitForSingleObject(process, INFINITE);
                waiter.close();
                let _ = CloseHandle(process);
            });
            Ok(pty)
        }
    }

    fn closed(&self) -> bool {
        self.state.lock().unwrap().closed
    }

    /// 回放缓冲与订阅在同一把锁下完成，输出不丢不重。
    fn attach(&self) -> (Vec<u8>, Receiver<Vec<u8>>) {
        let (tx, rx) = channel();
        let mut st = self.state.lock().unwrap();
        if !st.closed {
            st.sink = Some(tx);
        }
        (st.ring.clone(), rx)
    }

    fn write(&self, text: &str) {
        if !self.closed() {
            let _ = self.input.lock().unwrap().write_all(text.as_bytes());
        }
    }

    fn resize(&self, cols: i64, rows: i64) {
        if !self.closed() {
            unsafe {
                let _ = ResizePseudoConsole(self.console, COORD { X: cols.clamp(18, 500) as i16, Y: rows.clamp(5, 200) as i16 });
            }
        }
    }

    fn close(&self) {
        {
            let mut st = self.state.lock().unwrap();
            if st.closed {
                return;
            }
            st.closed = true;
        }
        // 锁外关闭：读线程要能继续排空
        unsafe { ClosePseudoConsole(self.console) }
    }
}

fn terminal(s: TcpStream, w: Arc<Mutex<TcpStream>>, context: &Context) {
    let pty = {
        let mut slot = context.pty.lock().unwrap();
        if slot.as_ref().is_none_or(|p| p.closed()) {
            match Pty::spawn(100, 30) {
                Ok(p) => *slot = Some(p),
                Err(e) => {
                    send(&w, ws::BINARY, e.as_bytes());
                    return;
                }
            }
        }
        slot.clone().unwrap()
    };
    let (replay, rx) = pty.attach();
    let writer = w.clone();
    std::thread::spawn(move || {
        if !replay.is_empty() && !send(&writer, ws::BINARY, &replay) {
            return;
        }
        while let Ok(mut batch) = rx.recv() {
            // 合并已排队的输出，减少帧数
            while batch.len() < 65536 && let Ok(more) = rx.try_recv() {
                batch.extend(more);
            }
            if !send(&writer, ws::BINARY, &batch) {
                return;
            }
        }
        send(&writer, ws::CLOSE, &1000u16.to_be_bytes());
    });
    messages(s, &w, |m| match m["t"].as_str() {
        Some("in") => pty.write(m["d"].as_str().unwrap_or("")),
        Some("resize") => pty.resize(m["cols"].as_i64().unwrap_or(100), m["rows"].as_i64().unwrap_or(30)),
        Some("destroy") => pty.close(),
        _ => {}
    });
}

// ── 屏幕标注：每个显示器一个穿透置顶窗口 ──
struct Shape {
    kind: String,
    text: String,
    at: [f64; 4],
    until: Instant,
}

struct Monitor {
    window: isize,
    primary: bool,
    shapes: Vec<Shape>,
    dirty: bool,
}

static MONITORS: LazyLock<Mutex<Vec<Monitor>>> = LazyLock::new(Default::default);
const KEY: COLORREF = COLORREF(0x00FF_00FF);
const RED: COLORREF = COLORREF(0x0000_45FF);

fn apply_shape(m: serde_json::Value) {
    let kind = m["kind"].as_str().unwrap_or("").to_string();
    let mut all = MONITORS.lock().unwrap();
    if kind == "clear" {
        for x in all.iter_mut() {
            x.shapes.clear();
            x.dirty = true;
        }
        return;
    }
    let index = m["monitor"].as_i64().filter(|&i| i >= 0 && (i as usize) < all.len()).map(|i| i as usize);
    let index = index.or_else(|| all.iter().position(|x| x.primary)).unwrap_or(0);
    let Some(target) = all.get_mut(index) else { return };
    let n = |k: &str| m[k].as_f64().unwrap_or(0.0).clamp(0.0, 1000.0);
    let ttl = m["ttl"].as_f64().unwrap_or(4000.0).clamp(200.0, 60_000.0);
    if target.shapes.len() >= 200 {
        target.shapes.remove(0);
    }
    target.shapes.push(Shape { kind, text: m["text"].as_str().unwrap_or("").chars().take(120).collect(), at: [n("x"), n("y"), n("x2"), n("y2")], until: Instant::now() + Duration::from_millis(ttl as u64) });
    target.dirty = true;
}

unsafe fn draw(dc: HDC, width: i32, height: i32, shapes: &[Shape]) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 5, RED);
        let red = CreateSolidBrush(RED);
        let black = CreateSolidBrush(COLORREF(0));
        let font = CreateFontW(-32, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, NONANTIALIASED_QUALITY, 0, w!("Microsoft YaHei UI"));
        let old_pen = SelectObject(dc, pen.into());
        let old_font = SelectObject(dc, font.into());
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        for s in shapes {
            let (x, y) = ((s.at[0] / 1000.0 * width as f64) as i32, (s.at[1] / 1000.0 * height as f64) as i32);
            let (x2, y2) = ((s.at[2] / 1000.0 * width as f64) as i32, (s.at[3] / 1000.0 * height as f64) as i32);
            match s.kind.as_str() {
                "circle" => {
                    let _ = Ellipse(dc, x.min(x2), y.min(y2), x.max(x2), y.max(y2));
                }
                "rect" => {
                    let _ = Rectangle(dc, x.min(x2), y.min(y2), x.max(x2), y.max(y2));
                }
                "arrow" => {
                    let _ = MoveToEx(dc, x, y, None);
                    let _ = LineTo(dc, x2, y2);
                    let angle = ((y2 - y) as f64).atan2((x2 - x) as f64);
                    let head = |a: f64| POINT { x: x2 - (22.0 * a.cos()) as i32, y: y2 - (22.0 * a.sin()) as i32 };
                    SelectObject(dc, red.into());
                    let _ = Polygon(dc, &[POINT { x: x2, y: y2 }, head(angle - 0.45), head(angle + 0.45)]);
                    SelectObject(dc, GetStockObject(NULL_BRUSH));
                }
                "number" => {
                    SelectObject(dc, red.into());
                    let _ = Ellipse(dc, x - 22, y - 22, x + 22, y + 22);
                    SelectObject(dc, GetStockObject(NULL_BRUSH));
                    let mut r = RECT { left: x - 22, top: y - 22, right: x + 22, bottom: y + 22 };
                    let mut t: Vec<u16> = s.text.encode_utf16().collect();
                    DrawTextW(dc, &mut t, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
                "text" => {
                    let t: Vec<u16> = s.text.encode_utf16().collect();
                    let mut size = SIZE::default();
                    let _ = GetTextExtentPoint32W(dc, &t, &mut size);
                    FillRect(dc, &RECT { left: x, top: y, right: x + size.cx + 8, bottom: y + size.cy + 4 }, black);
                    let _ = TextOutW(dc, x + 4, y + 2, &t);
                }
                _ => {}
            }
        }
        SelectObject(dc, old_brush);
        SelectObject(dc, old_font);
        SelectObject(dc, old_pen);
        for object in [HGDIOBJ::from(pen), red.into(), black.into(), font.into()] {
            let _ = DeleteObject(object);
        }
    }
}

unsafe extern "system" fn overlay_proc(h: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => {
                let mut all = MONITORS.lock().unwrap();
                if let Some(m) = all.iter_mut().find(|m| m.window == h.0 as isize) {
                    let before = m.shapes.len();
                    m.shapes.retain(|s| s.until > Instant::now());
                    if std::mem::take(&mut m.dirty) || before != m.shapes.len() {
                        drop(all);
                        let _ = InvalidateRect(Some(h), None, false);
                    }
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let mut r = RECT::default();
                let _ = GetClientRect(h, &mut r);
                let memory = CreateCompatibleDC(Some(dc));
                let bitmap = CreateCompatibleBitmap(dc, r.right.max(1), r.bottom.max(1));
                let old = SelectObject(memory, bitmap.into());
                let background = CreateSolidBrush(KEY);
                FillRect(memory, &r, background);
                if let Some(m) = MONITORS.lock().unwrap().iter().find(|m| m.window == h.0 as isize) {
                    draw(memory, r.right, r.bottom, &m.shapes);
                }
                let _ = BitBlt(dc, 0, 0, r.right, r.bottom, Some(memory), 0, 0, SRCCOPY);
                SelectObject(memory, old);
                let _ = DeleteObject(background.into());
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(memory);
                let _ = EndPaint(h, &ps);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, message, wp, lp),
        }
    }
}

unsafe extern "system" fn each_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    unsafe {
        let list = &mut *(list.0 as *mut Vec<(RECT, bool)>);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            list.push((info.rcMonitor, info.dwFlags & 1 != 0));
        }
        true.into()
    }
}

fn start_overlays() {
    std::thread::spawn(|| unsafe {
        let mut screens: Vec<(RECT, bool)> = Vec::new();
        let _ = EnumDisplayMonitors(None, None, Some(each_monitor), LPARAM(&mut screens as *mut _ as isize));
        let class = w!("NimbusOverlay");
        let instance = HINSTANCE(windows::Win32::System::LibraryLoader::GetModuleHandleW(None).unwrap_or_default().0);
        let wc = WNDCLASSW { lpfnWndProc: Some(overlay_proc), hInstance: instance, lpszClassName: class, ..Default::default() };
        RegisterClassW(&wc);
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        for (r, primary) in screens {
            let Ok(h) = CreateWindowExW(ex, class, PCWSTR::null(), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(instance), None) else { continue };
            let _ = SetLayeredWindowAttributes(h, KEY, 0, LWA_COLORKEY);
            // 标注不进入截图；旧系统不支持时保持可见
            let _ = SetWindowDisplayAffinity(h, WINDOW_DISPLAY_AFFINITY(0x11));
            MONITORS.lock().unwrap().push(Monitor { window: h.0 as isize, primary, shapes: Vec::new(), dirty: true });
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            SetTimer(Some(h), 1, 100, None);
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}
