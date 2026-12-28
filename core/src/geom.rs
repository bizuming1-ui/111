//! 坐标系：模型 0-1000 ⇄ 屏幕物理像素 ⇄ SendInput 绝对坐标。
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.y >= self.y && p.x < self.right() && p.y < self.bottom()
    }
    pub fn center(&self) -> Point {
        Point { x: self.x + self.w / 2, y: self.y + self.h / 2 }
    }
    pub fn area(&self) -> i64 {
        self.w.max(0) as i64 * self.h.max(0) as i64
    }
    /// 点到矩形的距离，点在内部时为 0。
    pub fn gap(&self, p: Point) -> f64 {
        let dx = (self.x - p.x).max(p.x - (self.right() - 1)).max(0) as f64;
        let dy = (self.y - p.y).max(p.y - (self.bottom() - 1)).max(0) as f64;
        (dx * dx + dy * dy).sqrt()
    }
    /// 把点收进矩形内部，离边缘至少 `inset` 像素（矩形太小时取中心）。
    pub fn inset_point(&self, p: Point, inset: i32) -> Point {
        let fit = |v: i32, start: i32, len: i32| {
            if len <= inset * 2 { start + len / 2 } else { v.clamp(start + inset, start + len - 1 - inset) }
        };
        Point { x: fit(p.x, self.x, self.w), y: fit(p.y, self.y, self.h) }
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        Rect { x, y, w: (self.right().min(o.right()) - x).max(0), h: (self.bottom().min(o.bottom()) - y).max(0) }
    }
}

/// 0-1000（允许小数，4K 上 0.1 ≈ 0.4 px）→ 像素。
pub fn norm_to_px(screen: Rect, nx: f64, ny: f64) -> Point {
    let f = |n: f64, origin: i32, len: i32| origin + (n.clamp(0.0, 1000.0) / 1000.0 * (len - 1).max(0) as f64).round() as i32;
    Point { x: f(nx, screen.x, screen.w), y: f(ny, screen.y, screen.h) }
}

/// 像素 → 0-1000（一位小数）。
pub fn px_to_norm(screen: Rect, p: Point) -> (f64, f64) {
    let f = |v: i32, origin: i32, len: i32| (((v - origin) as f64 / (len - 1).max(1) as f64) * 10000.0).round() / 10.0;
    (f(p.x, screen.x, screen.w), f(p.y, screen.y, screen.h))
}

/// SendInput 绝对坐标。Windows 按 floor(a * size / 65536) 还原像素，
/// 因此必须向上取整，否则部分像素会偏 1（原版用 65535/(size-1) 四舍五入）。
pub fn px_to_absolute(px: i32, origin: i32, size: i32) -> i32 {
    let size = size.max(1) as i64;
    let v = (px - origin).clamp(0, size as i32 - 1) as i64;
    ((v * 65536 + size - 1) / size) as i32
}

pub fn windows_absolute_to_px(a: i32, origin: i32, size: i32) -> i32 {
    origin + ((a as i64 * size as i64) / 65536) as i32
}

/// 放大图内的 0-1000 坐标 → 全屏像素。
pub fn zoom_to_px(region: Rect, nx: f64, ny: f64) -> Point {
    norm_to_px(region, nx, ny)
}

/// 紧接着上一次单击时，怎样避免被系统认成双击。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Separation {
    /// 离上一次够远，照点
    Clear,
    /// 在同一控件内错开到这个点，不必等待
    Shift(Point),
    /// 控件太小或未知：等过双击时限
    Wait,
}

/// `prev` 上一次按下的位置；`(w, h)` 系统双击判定框；`control` 目标控件的矩形。
pub fn separate_click(p: Point, prev: Point, (w, h): (i32, i32), control: Option<Rect>) -> Separation {
    if (p.x - prev.x).abs() > w || (p.y - prev.y).abs() > h {
        return Separation::Clear;
    }
    if let Some(r) = control {
        for dx in [w * 2, -w * 2] {
            let moved = Point { x: p.x + dx, y: p.y };
            if (moved.x - prev.x).abs() > w && r.inset_point(moved, 3) == moved {
                return Separation::Shift(moved);
            }
        }
    }
    Separation::Wait
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_mapping_is_exact_for_every_pixel() {
        for size in [800, 1280, 1366, 1600, 1920, 2560, 3440, 3840, 5120, 7680] {
            for px in 0..size {
                assert_eq!(windows_absolute_to_px(px_to_absolute(px, 0, size), 0, size), px, "size {size} px {px}");
            }
        }
    }

    #[test]
    fn norm_roundtrip_keeps_the_pixel() {
        let s = Rect::new(0, 0, 3840, 2160);
        for x in (0..3840).step_by(7) {
            let (nx, ny) = px_to_norm(s, Point { x, y: x % 2160 });
            let p = norm_to_px(s, nx, ny);
            assert_eq!(p.x, x);
        }
    }
}

#[cfg(test)]
mod separation_tests {
    use super::*;

    #[test]
    fn repeated_clicks_never_look_like_a_double_click() {
        let button = Rect::new(100, 100, 50, 22);
        let p = button.center();
        assert_eq!(separate_click(p, Point { x: p.x + 40, y: p.y }, (4, 4), Some(button)), Separation::Clear);
        let Separation::Shift(q) = separate_click(p, p, (4, 4), Some(button)) else { panic!() };
        assert!(button.contains(q) && (q.x - p.x).abs() > 4);
        // 第三次回到中心：与上一次的落点仍然分得开
        assert_eq!(separate_click(p, q, (4, 4), Some(button)), Separation::Clear);
        assert_eq!(separate_click(p, p, (4, 4), Some(Rect::new(p.x - 5, p.y - 5, 10, 10))), Separation::Wait);
        assert_eq!(separate_click(p, p, (4, 4), None), Separation::Wait);
    }
}
