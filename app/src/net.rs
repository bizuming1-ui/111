//! HTTPS 请求与 SSE 流式读取。两条线路：系统代理，或绕过代理直连；访问百炼官方接口时实测两条线路
//! 与两个地域接入点，走最快且认可 Key 的那条。传输层：Windows 用 WinHTTP，Linux 用 rustls + HTTP/2。
use crate::win::R;
use nimbus_core::qwen::{self, Probe};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[cfg(windows)]
#[path = "net_winhttp.rs"]
mod transport;
#[cfg(not(windows))]
#[path = "linux/net.rs"]
mod transport;
pub use transport::{Handle, Response};
use transport::{drop_pool, request_on};

static DIRECT: AtomicBool = AtomicBool::new(false);
static PROBE: Mutex<(Option<Instant>, String)> = Mutex::new((None, String::new()));
static HOST: AtomicUsize = AtomicUsize::new(0);
static REFRESHING: AtomicBool = AtomicBool::new(false);

/// 当前线路的连接僵死时丢弃它的连接池
pub fn reset() {
    drop_pool(DIRECT.load(Ordering::Relaxed));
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
    if probes.len() <= 1 && (mode != "auto" || !probes.first().is_some_and(|u| qwen::is_official(u))) {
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
    // 还没有任何结果（首次启动、直连失效之后）：持锁实测，同时到来的请求合并成一次。
    // 有答复就放行首个请求，慢的或不通的线路在后台测完再修正结论
    let (best, report) = measure_routes(probes, headers, mode, true);
    apply_route(&mut cache, best, report, mode)
}

fn refresh_routes(probes: &[String], headers: &str, mode: &str, cache: &Mutex<(Option<Instant>, String)>) {
    let (best, report) = measure_routes(probes, headers, mode, false);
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
/// `early`：首个有效答复后只再等 `PROBE_GRACE_MS`，其余结果由后台线程收齐后写回缓存。
fn measure_routes(probes: &[String], headers: &str, mode: &str, early: bool) -> (Option<(usize, bool, u64)>, String) {
    let (tx, rx) = channel::<Probe>();
    let mut jobs = 0;
    for (i, url) in probes.iter().enumerate() {
        for direct in [false, true].into_iter().filter(|&d| mode == "auto" || d == (mode == "direct")) {
            let (tx, url, headers) = (tx.clone(), url.clone(), headers.to_string());
            jobs += 1;
            std::thread::spawn(move || {
                // 第一次请求含建连，第二次才是热连接往返
                let measured = timed_get(direct, &url, &headers).and_then(|(status, cold)| {
                    let warm = timed_get(direct, &url, &headers).map_or(cold, |r| r.1);
                    (status < 500).then_some((status, warm))
                });
                let _ = tx.send((i, direct, measured));
            });
        }
    }
    drop(tx);
    let mut results: Vec<Probe> = Vec::new();
    let mut deadline: Option<Instant> = None;
    while results.len() < jobs {
        // 单个探测最长约两次 4 秒超时；20 秒只是兜底
        let wait = deadline.map_or(Duration::from_secs(20), |t| t.saturating_duration_since(Instant::now()));
        let Ok(r) = rx.recv_timeout(wait) else { break };
        if early && deadline.is_none() && r.2.is_some_and(|x| qwen::probe_answered(x.0)) {
            deadline = Some(Instant::now() + Duration::from_millis(qwen::PROBE_GRACE_MS));
        }
        results.push(r);
    }
    let outcome = (qwen::pick_route(&results), report(probes, &results));
    if early && results.len() < jobs {
        let (probes, mode) = (probes.to_vec(), mode.to_string());
        std::thread::spawn(move || {
            results.extend(rx.iter());
            if let Some(best) = qwen::pick_route(&results) {
                let mut cache = PROBE.lock().unwrap_or_else(|e| e.into_inner());
                apply_route(&mut cache, Some(best), report(&probes, &results), &mode);
            }
        });
    }
    outcome
}

fn report(probes: &[String], results: &[Probe]) -> String {
    let mut ordered = results.to_vec();
    ordered.sort_by_key(|r| (r.0, r.1));
    ordered.iter().map(|(i, d, r)| format!("{} {}: {}", probes[*i].split('/').nth(2).unwrap_or(""), if *d { "direct" } else { "system" }, r.map_or("unreachable".into(), |r| format!("{} ms", r.1)))).collect::<Vec<_>>().join("; ")
}

#[cfg_attr(not(windows), allow(dead_code))]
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

/// `slot` 在请求发出前就拿到句柄，其他线程可随时取消。
pub fn request(method: &str, url: &str, headers: &str, body: &[u8], timeout_ms: i32, slot: Arc<Handle>) -> R<Response> {
    let direct = DIRECT.load(Ordering::Relaxed);
    let cancel = slot.clone();
    let result = request_on(direct, method, url, headers, body, timeout_ms, slot);
    // 直连突然不通（换了网络）：退回系统代理，下次预热重新实测；主动取消的不算
    if direct && result.is_err() && !cancel.closed() {
        DIRECT.store(false, Ordering::Relaxed);
        PROBE.lock().unwrap_or_else(|e| e.into_inner()).0 = None;
    }
    result
}

