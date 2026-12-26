//! 虚拟网络与虚拟时钟：单元测试和浏览器模拟器用它驱动真实的调度循环。
use super::{Level, Sink, Transport};
use crate::sse::Ev;
use serde_json::{Value, json};

/// 按开启顺序描述每条请求的遭遇；超出列表的请求沿用最后一项。
#[derive(Clone, Copy, Debug)]
pub enum Fate {
    /// 开启后 `0` 毫秒返回完整回复
    Reply(u64),
    /// 永远不出声（接收超时后由传输层报错，与 WinHTTP 一致）
    Silent,
    /// `.0` 毫秒后返回 HTTP 状态 `.1`（0 = 网络错误）
    Fail(u64, u32),
}

#[derive(Debug)]
pub struct Opened {
    pub at: u64,
    pub lane: usize,
    pub level: Level,
    pub fresh: bool,
    pub closed: Option<u64>,
}

pub struct VirtualNet {
    pub now: u64,
    pub stall_ms: u64,
    pub fates: Vec<Fate>,
    /// 旧连接池已僵死：不换新连接的请求全部沉默
    pub stale: bool,
    pub opened: Vec<Opened>,
    queue: Vec<(u64, usize, Ev)>,
}

impl VirtualNet {
    pub fn new(fates: Vec<Fate>, stall_ms: u64) -> Self {
        Self { now: 0, stall_ms, fates, stale: false, opened: vec![], queue: vec![] }
    }
}

impl Transport for VirtualNet {
    fn now_ms(&mut self) -> u64 {
        self.now
    }
    fn open(&mut self, lane: usize, _route: usize, level: Level, fresh: bool, _messages: &[Value]) {
        self.opened.push(Opened { at: self.now, lane, level, fresh, closed: None });
        self.stale &= !fresh;
        let fate = if self.stale { Fate::Silent } else { self.fates.get(lane).or(self.fates.last()).copied().unwrap_or(Fate::Silent) };
        match fate {
            Fate::Reply(ms) => {
                let call = json!({ "id": "c", "type": "function", "function": { "name": "click", "arguments": "{\"x\":500,\"y\":500}" } });
                self.queue.push((self.now + ms, lane, Ev::Tool(call)));
                self.queue.push((self.now + ms, lane, Ev::Done("tool_calls".into())));
            }
            Fate::Silent => self.queue.push((self.now + self.stall_ms, lane, Ev::Error(0, "Network error: receive timed out".into()))),
            Fate::Fail(ms, status) => self.queue.push((self.now + ms, lane, Ev::Error(status, "simulated failure".into()))),
        }
    }
    fn close(&mut self, lane: usize) {
        let now = self.now;
        if let Some(o) = self.opened.iter_mut().find(|o| o.lane == lane) {
            o.closed.get_or_insert(now);
        }
        self.queue.retain(|e| e.1 != lane);
    }
    fn recv(&mut self, wait_ms: u64) -> Option<(usize, Ev)> {
        let next = self.queue.iter().enumerate().min_by_key(|(i, e)| (e.0, *i)).map(|(i, e)| (i, e.0));
        match next {
            Some((i, at)) if at <= self.now + wait_ms => {
                self.now = self.now.max(at);
                let e = self.queue.remove(i);
                Some((e.1, e.2))
            }
            _ => {
                self.now += wait_ms;
                None
            }
        }
    }
    fn sleep(&mut self, ms: u64) {
        self.now += ms;
    }
    fn typical_ttft(&mut self, _route: usize) -> f64 {
        0.0
    }
    fn succeeded(&mut self, _route: usize, _ttft_ms: u64) {}
    fn failed(&mut self, _route: usize, _status: u32) {}
}

#[derive(Default)]
pub struct Recorder {
    pub notes: Vec<String>,
    pub tools: usize,
}

impl Sink for Recorder {
    fn delta(&mut self, kind: &str, text: &str) {
        if kind == "status" {
            self.notes.push(text.into());
        }
    }
    fn tool(&mut self, _call: &Value) {
        self.tools += 1;
    }
    fn stop(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::race::{Policy, Reply, run};

    fn go(rescue_ms: u64, fates: Vec<Fate>) -> (Result<Reply, String>, VirtualNet, Recorder) {
        go_on(rescue_ms, fates, false)
    }

    fn go_on(rescue_ms: u64, fates: Vec<Fate>, stale: bool) -> (Result<Reply, String>, VirtualNet, Recorder) {
        let mut net = VirtualNet::new(fates, 45_000);
        net.stale = stale;
        let mut sink = Recorder::default();
        let p = Policy { race: 2, hedge_ms: 800, adaptive: true, stall_ms: 45_000, rescue_ms };
        let ids = vec!["a".to_string()];
        let mut messages = vec![json!({ "role": "user", "content": "hi" })];
        let r = run(&mut net, p, &ids, &ids, &mut messages, &mut sink);
        (r, net, sink)
    }

    /// 僵死连接：2.2 版一直在同一连接上重试直到报超时；现在 15 秒后换连接拿到回复。
    #[test]
    fn silent_connection_is_rescued() {
        let (old, ..) = go_on(0, vec![Fate::Reply(1500)], true);
        assert!(old.err().is_some_and(|e| e.contains("did not respond in time")));
        let (new, net, sink) = go_on(15_000, vec![Fate::Reply(1500)], true);
        let reply = new.unwrap();
        assert!(reply.ttft < 20_000, "{}", reply.ttft);
        assert_eq!((reply.calls.len(), sink.tools, sink.notes.len()), (1, 1, 1));
        assert!(net.opened.iter().any(|o| o.fresh));
        assert!(net.opened.iter().all(|o| o.closed.is_some()), "no request is left running");
    }

    /// 整轮共用计时器：40 秒处的 500 之后，重发请求只剩 10 秒。
    #[test]
    fn late_retry_is_not_starved() {
        let fates = vec![Fate::Fail(40_000, 500), Fate::Fail(40_000, 500), Fate::Reply(12_000)];
        assert!(go(0, fates.clone()).0.is_err());
        assert!(go(15_000, fates).0.is_ok());
    }

    #[test]
    fn healthy_replies_are_unchanged() {
        for fates in [vec![Fate::Reply(1200)], vec![Fate::Silent, Fate::Reply(900)]] {
            let (old, a, _) = go(0, fates.clone());
            let (new, b, sink) = go(15_000, fates);
            assert_eq!(old.unwrap().ttft, new.unwrap().ttft);
            assert_eq!(a.opened.len(), b.opened.len());
            assert!(sink.notes.is_empty());
        }
    }

    /// 原请求保留到有胜者为止：慢但正常的回复不会因为救援而丢失。
    #[test]
    fn slow_original_still_wins() {
        let (r, ..) = go(15_000, vec![Fate::Reply(20_000), Fate::Silent]);
        assert_eq!(r.unwrap().ttft, 20_000);
    }

    #[test]
    fn levels_escalate_and_total_silence_ends() {
        let (r, net, _) = go(15_000, vec![Fate::Silent]);
        assert!(r.is_err());
        let levels: Vec<Level> = net.opened.iter().filter(|o| o.fresh && o.at >= 15_000).map(|o| o.level).take(3).collect();
        assert_eq!(levels, [Level::Full, Level::NoVideo, Level::Light]);
        assert!(net.now <= 200_000, "{}", net.now);
    }

    #[test]
    fn auth_errors_fail_fast() {
        let (r, ..) = go(15_000, vec![Fate::Fail(200, 401)]);
        assert!(r.err().is_some_and(|e| e.contains("401")));
    }
}
