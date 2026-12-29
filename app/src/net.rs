//! WinHTTP：HTTPS 请求与 SSE 流式读取。证书、TLS 全交给 Windows，连接走 HTTP/2 连接池。
//! 两条线路：系统代理，或绕过代理直连；访问 DeepSeek 官方接口时实测两条线路，走最快的。
use crate::win::{R, wide};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};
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

fn new_session(direct: bool, http2: bool) -> Arc<Handle> {
    unsafe {
        let agent = wide("Nimbus/7.0");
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
static DIRECT: AtomicBool = AtomicBool::new(false);
static PROBE: Mutex<(Option<Instant>, String)> = Mutex::new((None, String::new()));
static HOST: AtomicUsize = AtomicUsize::new(0);
static REFRESHING: AtomicBool = AtomicBool::new(false);

fn session(direct: bool) -> Arc<Handle> {
    SESSIONS[direct as usize].lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| new_session(direct, true)).clone()
}

/// 当前线路与最近一次实测（状态栏、自检显示）。
pub fn route() -> String {
    let name = if DIRECT.load(Ordering::Relaxed) { "direct" } else { "system" };
    let probe = PROBE.lock().unwrap_or_else(|e| e.into_inner()).1.clone();
    if probe.is_empty() { name.into() } else { format!("{name} ({probe})") }
}

/// 发一个 GET 并读完，返回 (状态码, 耗时)。
fn timed_get(direct: bool, url: &str, headers: &str) -> Option<(u32, u64)> {
    let start = Instant::now();
    let r = request_on(direct, "GET", url, headers, &[], 4_000, Default::default()).ok()?;
    r.body(1 << 16).ok()?;
    Some((r.status, start.elapsed().as_millis() as u64))
}

/// 实测候选地址与两条线路，返回最快的地址下标。每 10 分钟最多测一次。
/// 只请求 `/models`：不发送屏幕、不消耗 Token。
pub fn choose(probes: &[String], headers: &str, mode: &str) -> usize {
    if mode == "direct" || mode == "system" {
        DIRECT.store(mode == "direct", Ordering::Relaxed);
    }
    if probes.len() <= 1 && (mode != "auto" || !probes.first().is_some_and(|u| nimbus_core::deepseek::is_official(u))) {
        if mode == "auto" {
            // 自建网关等其他地址一律跟随系统代理
            DIRECT.store(false, Ordering::Relaxed);
        }
        return 0;
    }
    let mut cache = PROBE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(at) = cache.0 {
        // 过期后先用现有线路立即返回，后台重测：任务中途的请求不再被实测拖住（稳定首字时间）
        if at.elapsed() >= Duration::from_secs(600) && !REFRESHING.swap(true, Ordering::SeqCst) {
            let (probes, headers, mode) = (probes.to_vec(), headers.to_string(), mode.to_string());
            std::thread::spawn(move || {
                refresh_routes(&probes, &headers, &mode, &PROBE);
                REFRESHING.store(false, Ordering::SeqCst);
            });
        }
        return HOST.load(Ordering::Relaxed).min(probes.len() - 1);
    }
    // 还没有任何结果（首次启动、直连失效之后）：持锁实测，同时到来的请求合并成一次
    let (best, report) = measure_routes(probes, headers, mode);
    apply_route(&mut cache, best, report, mode)
}

fn refresh_routes(probes: &[String], headers: &str, mode: &str, cache: &Mutex<(Option<Instant>, String)>) {
    let (best, report) = measure_routes(probes, headers, mode);
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    // 本次全部不通（网络瞬断）：保留原线路，下次过期再测
    if best.is_some() {
        apply_route(&mut cache, best, report, mode);
    } else {
        cache.0 = Some(Instant::now());
    }
}

fn apply_route(cache: &mut (Option<Instant>, String), best: Option<(usize, bool, u64)>, report: String, mode: &str) -> usize {
    *cache = (best.is_some().then(Instant::now), report);
    let (index, direct) = best.map_or((0, mode == "direct"), |b| (b.0, b.1));
    HOST.store(index, Ordering::Relaxed);
    DIRECT.store(direct, Ordering::Relaxed);
    index
}

/// 返回最快的 (地址下标, 是否直连, 毫秒) 与实测报告。
fn measure_routes(probes: &[String], headers: &str, mode: &str) -> (Option<(usize, bool, u64)>, String) {
    // 第一次请求含建连，第二次才是热连接往返
    let measure = |direct: bool, url: &str| {
        let (status, cold) = timed_get(direct, url, headers)?;
        let warm = timed_get(direct, url, headers).map_or(cold, |r| r.1);
        (status < 500).then_some((status, warm))
    };
    let results: Vec<(usize, bool, Option<(u32, u64)>)> = std::thread::scope(|s| {
        let measure = &measure;
        let jobs: Vec<_> = probes.iter().enumerate().flat_map(|(i, u)| {
            [false, true].into_iter().filter(|&d| mode == "auto" || d == (mode == "direct")).map(move |d| (i, d, s.spawn(move || measure(d, u))))
        }).collect();
        jobs.into_iter().map(|(i, d, j)| (i, d, j.join().ok().flatten())).collect()
    });
    // 同等速度时保留靠前的选项（首选域名、系统代理），差 15 ms 以上才换
    let mut best: Option<(usize, bool, u64)> = None;
    for &(i, d, r) in &results {
        if let Some((status, ms)) = r {
            // 直连的状态码须与代理一致，避免把网关拦截页当成“更快”
            let system = results.iter().find(|x| x.0 == i && !x.1).and_then(|x| x.2);
            if d && system.is_some_and(|x| x.0 != status) {
                continue;
            }
            if best.is_none_or(|b| nimbus_core::deepseek::prefer_direct(Some(b.2), Some(ms))) {
                best = Some((i, d, ms));
            }
        }
    }
    let report = results.iter().map(|(i, d, r)| format!("{} {}: {}", probes[*i].split('/').nth(2).unwrap_or(""), if *d { "direct" } else { "system" }, r.map_or("unreachable".into(), |r| format!("{} ms", r.1)))).collect::<Vec<_>>().join("; ");
    (best, report)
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
        let _ = WinHttpSetTimeouts(request, 10_000, 10_000, timeout_ms, timeout_ms);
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

/// `slot` 在请求发出前就拿到句柄，其他线程可随时取消。
pub fn request(method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i32, slot: Arc<Handle>) -> R<Response> {
    let direct = DIRECT.load(Ordering::Relaxed);
    let cancel = slot.clone();
    let result = request_on(direct, method, url, headers, body, timeout_ms, slot);
    // 直连突然不通（换了网络）：退回系统代理，下次预热重新实测；主动取消的不算
    if direct && result.is_err() && !cancel.get().is_null() {
        DIRECT.store(false, Ordering::Relaxed);
        PROBE.lock().unwrap_or_else(|e| e.into_inner()).0 = None;
    }
    result
}

fn request_on(direct: bool, method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i32, slot: Arc<Handle>) -> R<Response> {
    let url = parse_url(url)?;
    let (connect, pool) = open(direct, method, &url, headers, timeout_ms, body, &slot)?;
    let mut status = 0u32;
    let mut len = 4u32;
    unsafe {
        WinHttpQueryHeaders(slot.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut u32 as *mut _), &mut len, std::ptr::null_mut()).map_err(|e| e.to_string())?;
    }
    Ok(Response { status, handle: slot, _connect: connect, _session: pool })
}
