//! Linux 传输层：rustls + HTTP/2。连接池常驻、空闲时发 PING 保活、TLS 会话复用，首字时间只剩一次往返。
//! 接口与 WinHTTP 版一致：`Handle` 可从其他线程关闭以取消请求。
use super::parse_url;
use crate::win::R;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().expect("tokio runtime"));

/// 可被其他线程关闭（即取消正在进行的读写）
#[derive(Default)]
pub struct Handle {
    closed: AtomicBool,
    notify: Notify,
}

impl Handle {
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
    pub fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
    /// 运行一个请求阶段：超时或被取消时立即返回
    fn run<T>(&self, timeout: Duration, what: &str, work: impl Future<Output = Result<T, reqwest::Error>>) -> R<T> {
        RUNTIME.block_on(async {
            let cancelled = self.notify.notified();
            tokio::pin!(cancelled);
            cancelled.as_mut().enable();
            if self.closed() {
                return Err("cancelled".to_string());
            }
            tokio::select! {
                _ = cancelled => Err("cancelled".to_string()),
                r = tokio::time::timeout(timeout, work) => match r {
                    Err(_) => Err(format!("{what}: timed out after {} ms", timeout.as_millis())),
                    Ok(Err(e)) => Err(format!("{what}: {}", chain(&e))),
                    Ok(Ok(v)) => Ok(v),
                },
            }
        })
    }
}

fn chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        text = format!("{text}: {s}");
        source = s.source();
    }
    text
}

/// [系统代理, 直连]：各自保留连接池
static CLIENTS: [Mutex<Option<reqwest::Client>>; 2] = [Mutex::new(None), Mutex::new(None)];

fn client(direct: bool) -> R<reqwest::Client> {
    let mut slot = CLIENTS[direct as usize].lock().unwrap_or_else(|e| e.into_inner());
    if let Some(c) = slot.as_ref() {
        return Ok(c.clone());
    }
    let mut b = reqwest::Client::builder()
        .user_agent("Nimbus/8.0")
        .use_rustls_tls()
        .tcp_nodelay(true)
        .tcp_keepalive(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(10))
        .pool_idle_timeout(None)
        .http2_adaptive_window(true)
        .http2_keep_alive_interval(Duration::from_secs(15))
        .http2_keep_alive_timeout(Duration::from_secs(5))
        .http2_keep_alive_while_idle(true);
    if direct {
        b = b.no_proxy();
    }
    let c = b.build().map_err(|e| format!("Network error: {}", chain(&e)))?;
    *slot = Some(c.clone());
    Ok(c)
}

pub fn drop_pool(direct: bool) {
    *CLIENTS[direct as usize].lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub struct Response {
    pub status: u32,
    pub handle: Arc<Handle>,
    timeout: Duration,
    body: Mutex<(reqwest::Response, Vec<u8>)>,
}

impl Response {
    pub fn read(&self, buf: &mut [u8]) -> R<usize> {
        let mut body = self.body.lock().unwrap_or_else(|e| e.into_inner());
        if body.1.is_empty() {
            let chunk = self.handle.run(self.timeout, "Stream interrupted", body.0.chunk())?;
            match chunk {
                Some(c) => body.1 = c.to_vec(),
                None => return Ok(0),
            }
        }
        let n = body.1.len().min(buf.len());
        buf[..n].copy_from_slice(&body.1[..n]);
        body.1.drain(..n);
        Ok(n)
    }
    /// 首个分片到达立即返回（不等缓冲区填满）
    pub fn read_available(&self, buf: &mut [u8]) -> R<usize> {
        self.read(buf)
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
    let parsed = parse_url(url)?;
    let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
    let timeout = Duration::from_millis(timeout_ms.max(1) as u64);
    // 本机回环地址（本地模型、测试）永远不走代理
    let direct = direct || matches!(parsed.host.as_str(), "127.0.0.1" | "localhost");
    let mut request = client(direct)?.request(method, url);
    for line in headers.split("\r\n") {
        if let Some((k, v)) = line.split_once(':') {
            request = request.header(k.trim(), v.trim());
        }
    }
    if !body.is_empty() {
        request = request.body(body.to_vec());
    }
    let response = slot.run(timeout, "Network error", request.send())?;
    Ok(Response { status: response.status().as_u16() as u32, handle: slot, timeout, body: Mutex::new((response, Vec::new())) })
}
