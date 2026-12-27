//! 桌面视频流：任务期间持续录下“发生变化”的画面，每一步按真实时间间隔抽帧交给模型。
use crate::vision;
use crate::win::Frame;
use nimbus_core::image::change_ratio;
use nimbus_core::stream::sample_clip;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 帧宽度（约 600–800 Token/帧）；精确坐标仍以最后的原图为准。
const WIDTH: i32 = 1024;
const KEEP: usize = 48;

#[derive(Default)]
struct Tape {
    times: Vec<u64>,
    jpegs: Vec<String>,
    previous: Option<std::sync::Arc<Vec<u8>>>,
}

impl Tape {
    fn add(&mut self, raw: &Frame) {
        let small = vision::scaled(raw, 480);
        if self.previous.as_ref().is_some_and(|p| change_ratio(p, &small.bgra, 24) < 0.002) {
            return;
        }
        let Ok(jpeg) = vision::jpeg(&vision::scaled(raw, WIDTH), 60) else { return };
        self.previous = Some(small.bgra);
        self.times.push(crate::now_ms());
        self.jpegs.push(jpeg);
        if self.times.len() > KEEP {
            self.times.remove(0);
            self.jpegs.remove(0);
        }
    }
}

pub struct Recorder {
    tape: Arc<Mutex<Tape>>,
    running: Arc<AtomicBool>,
}

impl Recorder {
    /// 约 6 fps 检查画面；`paused` 返回 true 时（确认卡片打开）不录。
    pub fn start(paused: impl Fn() -> bool + Send + 'static) -> Self {
        let tape: Arc<Mutex<Tape>> = Default::default();
        let running = Arc::new(AtomicBool::new(true));
        let (t, r) = (tape.clone(), running.clone());
        std::thread::spawn(move || {
            while r.load(Ordering::Relaxed) {
                if !paused() && let Ok(raw) = vision::recent(Duration::from_millis(120)) {
                    t.lock().unwrap().add(&raw);
                }
                std::thread::sleep(Duration::from_millis(160));
            }
        });
        Recorder { tape, running }
    }

    /// 取走上一步以来的片段：(帧, fps)。画面没动过时返回 None。
    /// `now` 是刚截下的画面，保证片段一定以“此刻”结束；它也是下一段的起点。
    pub fn take(&self, now: &Frame, max: usize) -> Option<(Vec<String>, f64)> {
        let mut t = self.tape.lock().unwrap();
        t.add(now);
        let clip = sample_clip(&t.times, crate::now_ms(), max);
        let out = clip.map(|c| (c.frames.iter().map(|&i| t.jpegs[i].clone()).collect(), c.fps));
        if let Some(last) = t.jpegs.pop() {
            t.jpegs = vec![last];
            t.times = vec![crate::now_ms()];
        }
        out
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}
