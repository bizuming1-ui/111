//! WinHTTP 传输层：证书、TLS 全交给 Windows，连接走 HTTP/2 连接池。
use crate::win::{R, wide};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Networking::WinHttp::*;
use windows::core::PCWSTR;
use super::{Url, parse_url};

fn err(what: &str) -> String {
    format!("{what}: {}", windows::core::Error::from_thread())
}

/// 可被其他线程关闭的句柄（关闭即取消正在进行的读写）。
#[derive(Default)]
pub struct Handle(AtomicUsize);

impl Handle {
    /// 句柄是否已被关闭（主动取消）
    pub fn closed(&self) -> bool {
        self.get().is_null()
    }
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

fn new_session(direct: bool, http2: bool) -> Arc<Handle> {
    unsafe {
        let agent = wide("Nimbus/8.0");
        let open = |access| WinHttpOpen(PCWSTR(agent.as_ptr()), access, PCWSTR::null(), PCWSTR::null(), 0);
        let mut s = open(if direct { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY });
        if s.is_null() {
            s = open(WINHTTP_ACCESS_TYPE_DEFAULT_PROXY);
        }
        let option = |name: u32, value: u32| {
            // 旧版 Windows 不认识的选项直接忽略
            let _ = WinHttpSetOption(Some(s), name, Some(&value.to_le_bytes()));
        };
        option(WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, http2 as u32); // WINHTTP_PROTOCOL_FLAG_HTTP2
        // 步与步之间空闲的 HTTP/2 连接定时探活，僵死的连接不再等到下一次请求才发现
        option(WINHTTP_OPTION_HTTP2_KEEPALIVE, 15_000);
        // IPv6 不通的网络上立即并行尝试 IPv4
        option(WINHTTP_OPTION_IPV6_FAST_FALLBACK, 1);
        // 重建连接时少等往返
        option(WINHTTP_OPTION_TCP_FAST_OPEN, 1);
        option(WINHTTP_OPTION_TLS_FALSE_START, 1);
        Arc::new(Handle::new(s))
    }
}

/// [系统代理, 直连]：各自保留连接池，切换线路不丢另一条的热连接。
static SESSIONS: [Mutex<Option<Arc<Handle>>>; 2] = [Mutex::new(None), Mutex::new(None)];

fn session(direct: bool) -> Arc<Handle> {
    SESSIONS[direct as usize].lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| new_session(direct, true)).clone()
}

/// 丢弃某条线路的连接池：下一次请求重新建连。进行中的请求自己持有旧会话，不受影响。
pub fn drop_pool(direct: bool) {
    *SESSIONS[direct as usize].lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn open(direct: bool, method: &str, url: &Url, headers: &str, timeout_ms: i32, body: &[u8], slot: &Handle) -> R<(Handle, Arc<Handle>)> {
    unsafe {
        let host = wide(&url.host);
        let pool = session(direct);
        let connect = Handle::new(WinHttpConnect(pool.get(), PCWSTR(host.as_ptr()), url.port, 0));
        if connect.get().is_null() {
            return Err(err("Connect failed"));
        }
        let (m, p) = (wide(method), wide(&url.path));
        let request = WinHttpOpenRequest(connect.get(), PCWSTR(m.as_ptr()), PCWSTR(p.as_ptr()), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), if url.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) });
        if request.is_null() {
            return Err(err("Request failed"));
        }
        slot.0.store(request as usize, Ordering::SeqCst);
        // 域名解析与建连：正式请求最多 10 秒，线路探测与预热按它们自己的短超时
        let connect_ms = timeout_ms.min(10_000);
        let _ = WinHttpSetTimeouts(request, connect_ms, connect_ms, timeout_ms, timeout_ms);
        let h: Vec<u16> = headers.encode_utf16().collect();
        if !h.is_empty() {
            let _ = WinHttpAddRequestHeaders(request, &h, WINHTTP_ADDREQ_FLAG_ADD);
        }
        WinHttpSendRequest(request, None, Some(body.as_ptr() as *const _), body.len() as u32, body.len() as u32, 0).map_err(|e| format!("Network error: {e}"))?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).map_err(|e| format!("Network error: {e}"))?;
        Ok((connect, pool))
    }
}

pub struct Response {
    pub status: u32,
    pub handle: Arc<Handle>,
    _connect: Handle,
    // 字段顺序即释放顺序：请求、连接，最后才是会话
    _session: Arc<Handle>,
}

/// WinHTTP 要求子句柄先关：请求必须早于连接与（可能已被轮换掉的）会话。
/// `close` 是原子交换，调用方持有的同一个 `Handle` 之后再关也不会重复关闭。
impl Drop for Response {
    fn drop(&mut self) {
        self.handle.close();
    }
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
    /// 流式读取：先问有多少数据可读，只读这么多，首个分片到达立即返回（不等缓冲区填满）。
    pub fn read_available(&self, buf: &mut [u8]) -> R<usize> {
        let h = self.handle.get();
        if h.is_null() {
            return Err("cancelled".into());
        }
        let mut available = 0u32;
        unsafe { WinHttpQueryDataAvailable(h, &mut available).map_err(|e| format!("Stream interrupted: {e}"))? };
        if available == 0 {
            return Ok(0);
        }
        let n = (available as usize).min(buf.len());
        self.read(&mut buf[..n])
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

pub fn request_on(direct: bool, method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i32, slot: Arc<Handle>) -> R<Response> {
    let url = parse_url(url)?;
    let (connect, pool) = open(direct, method, &url, headers, timeout_ms, body, &slot)?;
    let mut status = 0u32;
    let mut len = 4u32;
    unsafe {
        WinHttpQueryHeaders(slot.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut _), &mut len, std::ptr::null_mut()).map_err(|e| e.to_string())?;
    }
    Ok(Response { status, handle: slot, _connect: connect, _session: pool })
}
