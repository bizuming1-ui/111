//! WinHTTP：HTTP/2 流式请求与 WebSocket。系统代理、证书、TLS 全交给 Windows。
use crate::win::{R, wide};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use windows::Win32::Networking::WinHttp::*;
use windows::core::PCWSTR;

fn err(what: &str) -> String {
    format!("{what}: {}", windows::core::Error::from_thread())
}

/// 可被其他线程关闭的句柄（关闭即取消正在进行的读写）。
#[derive(Default)]
pub struct Handle(AtomicUsize);

impl Handle {
    fn new(p: *mut std::ffi::c_void) -> Self {
        Self(AtomicUsize::new(p as usize))
    }
    fn get(&self) -> *mut std::ffi::c_void {
        self.0.load(Ordering::SeqCst) as *mut _
    }
    pub fn close(&self) {
        let p = self.0.swap(0, Ordering::SeqCst);
        if p != 0 {
            unsafe {
                let _ = WinHttpCloseHandle(p as *mut _);
            }
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        self.close();
    }
}

fn session() -> *mut std::ffi::c_void {
    static SESSION: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *SESSION.get_or_init(|| unsafe {
        let agent = wide("Nimbus/2.0");
        let mut s = WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        if s.is_null() {
            s = WinHttpOpen(PCWSTR(agent.as_ptr()), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, PCWSTR::null(), PCWSTR::null(), 0);
        }
        let h2 = 1u32; // WINHTTP_PROTOCOL_FLAG_HTTP2
        let _ = WinHttpSetOption(Some(s), WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, Some(&h2.to_le_bytes()));
        s as usize
    }) as *mut _
}

pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn parse_url(url: &str) -> R<Url> {
    let (scheme, rest) = url.split_once("://").ok_or_else(|| format!("Bad URL: {url}"))?;
    let secure = matches!(scheme, "https" | "wss");
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| "Bad port")?),
        None => (authority, if secure { 443 } else { 80 }),
    };
    Ok(Url { secure, host: host.into(), port, path: path.into() })
}

fn open(method: &str, url: &Url, headers: &str, timeout_ms: i32, websocket: bool, body: &[u8], slot: &Handle) -> R<Handle> {
    unsafe {
        let host = wide(&url.host);
        let connect = Handle::new(WinHttpConnect(session(), PCWSTR(host.as_ptr()), url.port, 0));
        if connect.get().is_null() {
            return Err(err("Connect failed"));
        }
        let (m, p) = (wide(method), wide(&url.path));
        let request = WinHttpOpenRequest(connect.get(), PCWSTR(m.as_ptr()), PCWSTR(p.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if url.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) });
        if request.is_null() {
            return Err(err("Request failed"));
        }
        slot.0.store(request as usize, Ordering::SeqCst);
        let _ = WinHttpSetTimeouts(request, 10_000, 10_000, timeout_ms, timeout_ms);
        if websocket {
            WinHttpSetOption(Some(request), WINHTTP_OPTION_UPGRADE_TO_WEB_SOCKET, None).map_err(|e| format!("WebSocket unsupported: {e}"))?;
        }
        let h: Vec<u16> = headers.encode_utf16().collect();
        if !h.is_empty() {
            let _ = WinHttpAddRequestHeaders(request, &h, WINHTTP_ADDREQ_FLAG_ADD);
        }
        WinHttpSendRequest(request, None, Some(body.as_ptr() as *const _), body.len() as u32, body.len() as u32, 0).map_err(|e| format!("Network error: {e}"))?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).map_err(|e| format!("Network error: {e}"))?;
        Ok(connect)
    }
}

pub struct Response {
    pub status: u32,
    pub handle: Arc<Handle>,
    _connect: Handle,
}

impl Response {
    pub fn read(&self, buf: &mut [u8]) -> R<usize> {
        let h = self.handle.get();
        if h.is_null() {
            return Err("cancelled".into());
        }
        let mut n = 0u32;
        unsafe { WinHttpReadData(h, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n).map_err(|e| format!("Stream interrupted: {e}"))? };
        Ok(n as usize)
    }
    pub fn body(&self, limit: usize) -> R<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let n = self.read(&mut buf)?;
            if n == 0 || out.len() >= limit {
                return Ok(out);
            }
            out.extend_from_slice(&buf[..n]);
        }
    }
}

/// `slot` 在请求发出前就拿到句柄，其他线程可随时取消。
pub fn request(method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i32, slot: Arc<Handle>) -> R<Response> {
    let url = parse_url(url)?;
    let connect = open(method, &url, headers, timeout_ms, false, body, &slot)?;
    let mut status = 0u32;
    let mut len = 4u32;
    unsafe {
        WinHttpQueryHeaders(slot.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut _), &mut len, std::ptr::null_mut()).map_err(|e| e.to_string())?;
    }
    Ok(Response { status, handle: slot, _connect: connect })
}

/// WebSocket：后台线程收消息，主线程带超时读取。
pub struct Socket {
    ws: Arc<Handle>,
    _connect: Handle,
    inbox: Receiver<R<String>>,
}

impl Socket {
    pub fn connect(url: &str, key: &str) -> R<Self> {
        let url = parse_url(url)?;
        let slot = Handle::default();
        let headers = format!("Authorization: Bearer {key}\r\n");
        let connect = open("GET", &url, &headers, 60_000, true, &[], &slot)?;
        let ws = unsafe { WinHttpWebSocketCompleteUpgrade(slot.get(), None) };
        if ws.is_null() {
            let mut status = 0u32;
            let mut len = 4u32;
            unsafe {
                let _ = WinHttpQueryHeaders(slot.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut _), &mut len, std::ptr::null_mut());
            }
            return Err(format!("HTTP {status} WebSocket upgrade refused"));
        }
        slot.close();
        let ws = Arc::new(Handle::new(ws));
        let (tx, inbox) = channel();
        let reader = ws.clone();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65536];
            let mut message = Vec::new();
            loop {
                let h = reader.get();
                if h.is_null() {
                    break;
                }
                let (mut n, mut kind) = (0u32, WINHTTP_WEB_SOCKET_BUFFER_TYPE(0));
                let code = unsafe { WinHttpWebSocketReceive(h, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut n, &mut kind) };
                if code != 0 || kind == WINHTTP_WEB_SOCKET_CLOSE_BUFFER_TYPE {
                    let _ = tx.send(Err(format!("WebSocket closed (code {code})")));
                    break;
                }
                message.extend_from_slice(&buf[..n as usize]);
                if kind == WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE || kind == WINHTTP_WEB_SOCKET_BINARY_MESSAGE_BUFFER_TYPE {
                    if tx.send(Ok(String::from_utf8_lossy(&message).into_owned())).is_err() {
                        break;
                    }
                    message.clear();
                }
            }
        });
        Ok(Self { ws, _connect: connect, inbox })
    }

    pub fn send(&self, text: &str) -> R<()> {
        let h = self.ws.get();
        if h.is_null() {
            return Err("WebSocket closed".into());
        }
        let code = unsafe { WinHttpWebSocketSend(h, WINHTTP_WEB_SOCKET_UTF8_MESSAGE_BUFFER_TYPE, Some(text.as_bytes())) };
        if code == 0 { Ok(()) } else { Err(format!("WebSocket send failed (code {code})")) }
    }

    /// Ok(None) 表示这段时间内没有消息。
    pub fn recv(&self, wait: Duration) -> R<Option<String>> {
        match self.inbox.recv_timeout(wait) {
            Ok(m) => m.map(Some),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(_) => Err("WebSocket closed".into()),
        }
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        self.ws.close();
    }
}
