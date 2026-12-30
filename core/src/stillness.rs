//! 动画感知的“画面稳定”判定。视频、转圈、轮播会让整屏永远静止不下来，旧判定只能等满上限。
//! 这里把画面分成小格：持续不停变化的格子认定为动画并忽略，其余部分静止即算稳定。
//! 它只是原判定之外的一条提前放行条件，不会让没有动画的画面更早放行。
use crate::image::changed_pixels;

const COLS: usize = 16;
const ROWS: usize = 9;
/// 两次变化间隔不超过这么久，算“持续在动”
const GAP_MS: u64 = 150;
/// 动画格子超过一半时是整页在动（滚动、切页），不能忽略
const MAX_ANIMATED: usize = COLS * ROWS / 2;

#[derive(Clone, Copy, Default)]
struct Tile {
    since: u64,
    last: u64,
}

pub struct Stillness {
    tiles: [Tile; COLS * ROWS],
    /// 持续变化超过这么久才认定是动画
    span: u64,
    calm_since: u64,
}

impl Stillness {
    pub fn new(span_ms: u64) -> Self {
        Stillness { tiles: [Tile::default(); COLS * ROWS], span: span_ms, calm_since: 0 }
    }

    /// 喂入相邻两帧（BGRA，同尺寸）。返回“忽略动画区域后”已经静止了多少毫秒；
    /// 动画范围太大时返回 0。`now` 是从开始观察起的毫秒数。
    pub fn feed(&mut self, now: u64, previous: &[u8], current: &[u8], w: usize, h: usize) -> u64 {
        if previous.len() != current.len() || current.len() < w * h * 4 || w < COLS || h < ROWS {
            self.calm_since = now;
            return 0;
        }
        let (mut animated, mut other) = (0usize, 0usize);
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let (col, row) = (i % COLS, i / COLS);
            let (x0, x1) = (col * w / COLS, (col + 1) * w / COLS);
            let changed: usize = (row * h / ROWS..(row + 1) * h / ROWS)
                .map(|y| {
                    let r = (y * w + x0) * 4..(y * w + x1) * 4;
                    changed_pixels(&previous[r.clone()], &current[r], 24)
                })
                .sum();
            if changed > 0 {
                if tile.last == 0 || now.saturating_sub(tile.last) > GAP_MS {
                    tile.since = now;
                }
                tile.last = now.max(1);
            }
            let alive = tile.last != 0 && now.saturating_sub(tile.last) <= GAP_MS;
            if alive && tile.last - tile.since >= self.span {
                animated += 1;
            } else {
                other += changed;
            }
        }
        // 与原判定同样的门槛：变化像素不足千分之一算静止
        if other * 1000 >= w * h || animated > MAX_ANIMATED || animated == 0 {
            self.calm_since = now;
            return 0;
        }
        now - self.calm_since
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const W: usize = 480;
    const H: usize = 270;

    fn block(f: &mut [u8], x: usize, y: usize, w: usize, h: usize, v: u8) {
        for yy in y..y + h {
            f[(yy * W + x) * 4..(yy * W + x + w) * 4].fill(v);
        }
    }

    fn run(frames: impl Fn(u64) -> Vec<u8>) -> Option<u64> {
        let mut s = Stillness::new(400);
        let mut previous = frames(0);
        for t in (12..2000).step_by(12) {
            let current = frames(t);
            if s.feed(t, &previous, &current, W, H) >= 40 {
                return Some(t);
            }
            previous = current;
        }
        None
    }

    #[test]
    fn a_playing_video_no_longer_blocks_settling() {
        let at = run(|t| {
            let mut f = vec![0u8; W * H * 4];
            block(&mut f, 100, 60, 150, 90, (t / 12 * 37 % 200) as u8 + 30);
            f
        })
        .expect("settles");
        assert!((400..700).contains(&at), "{at}");
    }

    #[test]
    fn full_screen_motion_and_still_screens_are_left_to_the_original_rule() {
        assert_eq!(run(|t| vec![(t / 12 * 37 % 200) as u8; W * H * 4]), None, "scrolling / transition");
        assert_eq!(run(|_| vec![7; W * H * 4]), None, "nothing animates");
    }

    #[test]
    fn content_still_loading_next_to_a_video_is_waited_for() {
        let at = run(|t| {
            let mut f = vec![0u8; W * H * 4];
            block(&mut f, 0, 0, 90, 90, (t / 12 * 37 % 200) as u8 + 30);
            // 页面另一处在 900 ms 时才渲染出内容
            if t >= 900 {
                block(&mut f, 200, 150, 200, 80, 255);
            }
            f
        })
        .expect("settles");
        // 900 ms 前可能放行一次（那时其余部分确实静止）；之后一定不能在内容出现的瞬间放行
        assert!(!(900..940).contains(&at), "{at}");
    }
}
