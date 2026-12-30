//! 连点时的连续光标轨迹：飞向下一个目标，但在进入“点击复核区域”之前停住，
//! 避免自己的悬停高亮让复核误以为画面变了。
use crate::geom::{Point, Rect};

/// 短于这个距离不值得做动画
const MIN_TRAVEL: f64 = 24.0;
/// 单次飞行的最长时间
pub const MAX_FLIGHT_MS: u64 = 24;

fn lerp(a: Point, b: Point, t: f64) -> Point {
    Point { x: a.x + ((b.x - a.x) as f64 * t).round() as i32, y: a.y + ((b.y - a.y) as f64 * t).round() as i32 }
}

fn distance(a: Point, b: Point) -> f64 {
    (((a.x - b.x) as f64).powi(2) + ((a.y - b.y) as f64).powi(2)).sqrt()
}

/// 从 `from` 朝 `target` 飞到 `keep_out` 边界之外的最远点。距离太短时返回 `None`。
pub fn approach(from: Point, target: Point, keep_out: Rect) -> Option<Point> {
    // 线段与矩形求首个进入参数（slab 法）
    let mut enter = 0f64;
    for (p, d, lo, hi) in [(from.x, target.x - from.x, keep_out.x, keep_out.right()), (from.y, target.y - from.y, keep_out.y, keep_out.bottom())] {
        if d != 0 {
            let (a, b) = ((lo - p) as f64 / d as f64, (hi - p) as f64 / d as f64);
            enter = enter.max(a.min(b));
        }
    }
    let end = lerp(from, target, (enter - 0.02).clamp(0.0, 1.0));
    (!keep_out.contains(end) && distance(from, end) >= MIN_TRAVEL).then_some(end)
}

/// 飞行时间：随距离增长，封顶 24 ms。
pub fn flight_ms(from: Point, to: Point) -> u64 {
    ((distance(from, to) * 0.04) as u64).clamp(6, MAX_FLIGHT_MS)
}

/// 缓出轨迹上时间比例 `t`（0–1）处的点：起步即全速，接近时放缓但不停住。
pub fn at(from: Point, to: Point, t: f64) -> Point {
    let t = t.clamp(0.0, 1.0);
    // 缓出但不刹停：起步 1.5 倍均速、到终点仍有 0.5 倍均速，接着的落点按下不会先看到光标停住
    lerp(from, to, t * (1.5 - 0.5 * t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flight_moves_forward_and_never_brakes_to_a_stop() {
        let (from, to) = (Point { x: 0, y: 0 }, Point { x: 1000, y: 0 });
        let xs: Vec<i32> = (0..=10).map(|i| at(from, to, i as f64 / 10.0).x).collect();
        assert_eq!((xs[0], xs[10]), (0, 1000));
        let steps: Vec<i32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
        // 每一段都在前进、逐段放缓，但最后一段仍有均速的一半以上
        assert!(steps.windows(2).all(|s| s[1] <= s[0]) && steps[9] >= 50, "{steps:?}");
    }

    #[test]
    fn never_enters_the_check_area() {
        let target = Point { x: 900, y: 500 };
        let keep = Rect::new(756, 416, 288, 168);
        for x in (0..1920).step_by(37) {
            for y in (0..1080).step_by(41) {
                let from = Point { x, y };
                if let Some(end) = approach(from, target, keep) {
                    assert!(!keep.contains(end), "{from:?} -> {end:?}");
                    for i in 0..=20 {
                        assert!(!keep.contains(at(from, end, i as f64 / 20.0)));
                    }
                }
            }
        }
        assert!(approach(Point { x: 890, y: 500 }, target, keep).is_none(), "already inside");
        assert_eq!(at(target, Point { x: 0, y: 0 }, 1.0), Point { x: 0, y: 0 });
    }
}
