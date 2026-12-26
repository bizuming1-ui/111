//! 一轮模型调用的调度：对冲、故障切换、静默救援。
//! 网络与时钟由 `Transport` 提供：exe 用 WinHTTP，模拟器与单元测试用虚拟时钟，循环本身是同一份。
use crate::sse::Ev;
use crate::stream;
use serde_json::Value;

/// 救援请求的负载档位。对话本身不被改动，下一步仍是完整质量。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Level {
    /// 与原请求完全相同
    Full,
    /// 去掉视频片段，原图截图全部保留
    NoVideo,
    /// 再把思考强度降到 low
    Light,
}

const RESCUES: [Level; 3] = [Level::Full, Level::NoVideo, Level::Light];

#[derive(Clone, Copy)]
pub struct Policy {
    pub race: usize,
    pub hedge_ms: u64,
    /// `duplicateHedge = adaptive`：同一路由的第二份请求按历史首 Token 时间延后
    pub adaptive: bool,
    pub stall_ms: u64,
    /// 这么久没有任何输出就换新连接补发；0 = 关闭（2.2 版行为）
    pub rescue_ms: u64,
}

#[derive(Default)]
pub struct Reply {
    pub content: String,
    pub reasoning: String,
    pub calls: Vec<Value>,
    pub usage: [u64; 5],
    pub finish: String,
    pub ttft: u64,
    pub elapsed: u64,
    pub lanes: usize,
    pub route: String,
    pub routes: usize,
}

pub trait Sink {
    fn delta(&mut self, kind: &str, text: &str);
    fn tool(&mut self, call: &Value);
    fn stop(&self) -> bool;
}

pub trait Transport {
    fn now_ms(&mut self) -> u64;
    /// 开第 `lane` 条请求。`fresh` 表示丢弃旧连接池，重新建 TCP/TLS。
    fn open(&mut self, lane: usize, route: usize, level: Level, fresh: bool, messages: &[Value]);
    fn close(&mut self, lane: usize);
    /// 最多等 `wait_ms`
    fn recv(&mut self, wait_ms: u64) -> Option<(usize, Ev)>;
    fn sleep(&mut self, ms: u64);
    /// 路由的历史首 Token 时间（毫秒，0 = 没有记录）
    fn typical_ttft(&mut self, route: usize) -> f64;
    fn succeeded(&mut self, route: usize, ttft_ms: u64);
    fn failed(&mut self, route: usize, status: u32);
}

struct Lane {
    route: usize,
    opened: u64,
}

fn cancel<T: Transport>(net: &mut T, lanes: &mut [Option<Lane>], keep: Option<usize>) {
    for (i, lane) in lanes.iter_mut().enumerate() {
        if Some(i) != keep && lane.take().is_some() {
            net.close(i);
        }
    }
}

/// 首个产出内容的请求胜出，其余取消，只执行胜者的动作。
/// `ids[i]`、`labels[i]` 描述第 i 条路由（按优先级排好序，至少一条）。
pub fn run<T: Transport>(net: &mut T, p: Policy, ids: &[String], labels: &[String], messages: &mut Vec<Value>, sink: &mut dyn Sink) -> Result<Reply, String> {
    if ids.is_empty() {
        return Err("No model route is configured".into());
    }
    let distinct = ids.iter().collect::<std::collections::HashSet<_>>().len();
    let start = net.now_ms();
    // 本次尝试的起点；胜者中途断流后重新计时
    let mut epoch = start;
    let mut lanes: Vec<Option<Lane>> = Vec::new();
    let mut winner: Option<usize> = None;
    let mut reply = Reply { routes: ids.len(), ..Default::default() };
    let (mut failures, mut started, mut rescues) = (0usize, 0usize, 0usize);
    let mut last_open;
    let (mut unmarked, mut unvideoed) = (false, false);
    macro_rules! open {
        ($level:expr, $fresh:expr) => {{
            let route = started % ids.len();
            last_open = net.now_ms();
            net.open(lanes.len(), route, $level, $fresh, messages);
            lanes.push(Some(Lane { route, opened: last_open }));
            started += 1;
        }};
    }
    open!(Level::Full, false);
    loop {
        if sink.stop() {
            cancel(net, &mut lanes, None);
            return Err("NIMBUS_STOP".into());
        }
        if winner.is_none() {
            let now = net.now_ms();
            let live = lanes.iter().filter(|l| l.is_some()).count();
            if p.race > 1 && live < p.race && started < p.race {
                let next = started % ids.len();
                let mut wait = p.hedge_ms;
                if p.adaptive && lanes.iter().flatten().any(|l| ids[l.route] == ids[next]) {
                    let t = net.typical_ttft(next);
                    wait = wait.max(if t <= 0.0 { 2500 } else { (2.0 * t).clamp(1000.0, 8000.0) as u64 });
                }
                if now - epoch >= wait * started as u64 {
                    open!(Level::Full, false);
                }
            }
            let quiet = now.saturating_sub(last_open);
            if p.rescue_ms > 0 && rescues < RESCUES.len() && quiet >= p.rescue_ms {
                let level = RESCUES[rescues];
                rescues += 1;
                sink.delta("status", &format!("Model silent for {} s · backup request {rescues}/{} on a new connection", (now - epoch) / 1000, RESCUES.len()));
                open!(level, true);
            } else if (p.rescue_ms == 0 && now - epoch > p.stall_ms + 5_000) || (p.rescue_ms > 0 && rescues == RESCUES.len() && quiet > p.stall_ms + 5_000) {
                cancel(net, &mut lanes, None);
                // 前半句与旧版一致，便于在日志里检索
                return Err(format!("The model did not respond in time ({started} requests over {} s; check network, proxy and quota)", (now - start) / 1000));
            }
        }
        let Some((id, event)) = net.recv(20) else { continue };
        if lanes.get(id).is_none_or(Option::is_none) || winner.is_some_and(|w| w != id) {
            continue;
        }
        if let Ev::Error(status, message) = event {
            let lane = lanes[id].take().expect("checked above");
            net.close(id);
            net.failed(lane.route, status);
            failures += 1;
            // 服务端拒绝缓存标记：还原格式后重发
            if status == 400 && !unmarked && message.to_lowercase().contains("cache") && stream::strip_cache_marks(messages) {
                unmarked = true;
                winner = None;
                open!(Level::Full, false);
                continue;
            }
            // 接口不接受视频帧序列：去掉视频、只用截图重发
            if status == 400 && !unvideoed && stream::strip_video(messages) {
                unvideoed = true;
                winner = None;
                open!(Level::Full, false);
                continue;
            }
            // 已经吐出内容的流中断：保留完整动作，不重发
            if winner == Some(id) {
                if !reply.calls.is_empty() || !reply.content.is_empty() {
                    reply.finish = "interrupted".into();
                    break;
                }
                // 只有思考内容：丢弃后重来，时限从现在算起
                winner = None;
                reply.reasoning.clear();
                epoch = net.now_ms();
                rescues = 0;
            }
            if lanes.iter().any(Option::is_some) {
                continue;
            }
            let retryable = status == 0 || status == 429 || status >= 500 || ((status == 401 || status == 403) && distinct > failures);
            if !retryable || failures >= 4.max(distinct + 1) {
                let explain = match status {
                    401 => "Invalid API Key (HTTP 401). Check the key and region in Settings. ",
                    403 => "Access denied or free quota exhausted (HTTP 403). Check billing in the Model Studio console. ",
                    429 => "Rate limited (HTTP 429). ",
                    _ => "",
                };
                return Err(format!("{explain}HTTP {status}: {message}"));
            }
            if status == 429 || status == 0 || status >= 500 {
                let until = net.now_ms() + 400 * failures as u64;
                while net.now_ms() < until && !sink.stop() {
                    net.sleep(30);
                }
            }
            open!(Level::Full, status == 0 && p.rescue_ms > 0);
            continue;
        }
        if winner.is_none() {
            winner = Some(id);
            let now = net.now_ms();
            reply.ttft = now - start;
            let (route, opened) = lanes[id].as_ref().map(|l| (l.route, l.opened)).expect("checked above");
            reply.route = labels[route].clone();
            // 记这条请求自己的首 Token 时间，救援前的静默不污染对冲统计
            net.succeeded(route, now - opened);
            cancel(net, &mut lanes, winner);
        }
        match event {
            Ev::Reasoning(t) => {
                reply.reasoning.push_str(&t);
                sink.delta("thinking", &t);
            }
            Ev::Text(t) => {
                reply.content.push_str(&t);
                sink.delta("text", &t);
            }
            Ev::Pending => sink.delta("tool_pending", ""),
            Ev::Tool(call) => {
                for call in stream::expand(&call) {
                    reply.calls.push(call.clone());
                    sink.tool(&call);
                }
            }
            Ev::Usage(u) => reply.usage = u,
            Ev::Done(f) => {
                reply.finish = f;
                break;
            }
            Ev::Error(..) => unreachable!(),
        }
    }
    cancel(net, &mut lanes, None);
    reply.elapsed = net.now_ms() - start;
    reply.lanes = started.max(1);
    Ok(reply)
}

pub mod virtual_net;
