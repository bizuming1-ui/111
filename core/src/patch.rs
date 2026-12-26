//! 点击前复核（源自 sayhand 的思路）：比较“模型看到的画面”与“此刻画面”中目标周围的小块。
//! 没变 → 直接点；整块平移了 → 跟过去；内容换了 → 不点，让模型重新看。
use crate::geom::{Point, Rect};
use serde::{Deserialize, Serialize};

/// 目标周围比较区域的半宽高（1080p 基准）。
pub const HALF_W: i32 = 48;
pub const HALF_H: i32 = 28;
const PIXEL_DIFF: i32 = 24;
/// 区域内超过该比例的像素变化才算“变了”（闪烁的光标远低于它）。
const CHANGED: f64 = 0.12;
/// 搬移后允许的残差比例。
const MATCHED: f64 = 0.04;

#[derive(Clone)]
pub struct Gray {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}

impl Gray {
    pub fn from_bgra(w: i32, h: i32, bgra: &[u8]) -> Self {
        let data = bgra.chunks_exact(4).map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
        Self { w, h, data }
    }
    fn at(&self, x: i32, y: i32) -> i32 {
        self.data[(y * self.w + x) as usize] as i32
    }
    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
}

/// `r` 内变化像素占比；`(dx,dy)` 为在新图中的平移量。超过 `stop` 提前返回。
fn diff_ratio(old: &Gray, new: &Gray, r: Rect, dx: i32, dy: i32, step: usize, stop: f64) -> f64 {
    let total = ((r.w as usize).div_ceil(step) * (r.h as usize).div_ceil(step)).max(1);
    let budget = (total as f64 * stop) as usize;
    let mut bad = 0usize;
    for y in (r.y..r.bottom()).step_by(step) {
        for x in (r.x..r.right()).step_by(step) {
            if (old.at(x, y) - new.at(x + dx, y + dy)).abs() > PIXEL_DIFF {
                bad += 1;
                if bad > budget {
                    return 1.0;
                }
            }
        }
    }
    bad as f64 / total as f64
}

/// 纹理太少（纯色）的小块无法可靠定位。
fn textured(img: &Gray, r: Rect) -> bool {
    let mut edges = 0usize;
    for y in r.y..r.bottom() {
        for x in r.x + 1..r.right() {
            if (img.at(x, y) - img.at(x - 1, y)).abs() > PIXEL_DIFF {
                edges += 1;
            }
        }
    }
    edges * 100 > r.area() as usize
}

/// 原画面的笔画/边框有多少在新画面里消失了。浅色弹窗盖住浅色界面时亮度差很小，
/// 但文字和边框会消失，只看亮度差会漏判。
fn lost_edges(old: &Gray, new: &Gray, r: Rect) -> f64 {
    let (mut edges, mut lost) = (0usize, 0usize);
    for y in r.y..r.bottom() {
        for x in r.x + 1..r.right() {
            let was = old.at(x, y) - old.at(x - 1, y);
            if was.abs() > 12 {
                edges += 1;
                if (new.at(x, y) - new.at(x - 1, y) - was).abs() > was.abs() / 2 {
                    lost += 1;
                }
            }
        }
    }
    if edges < 24 { 0.0 } else { lost as f64 / edges as f64 }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Verdict {
    Same,
    Moved { dx: i32, dy: i32 },
    Changed,
}

/// 按屏幕高度缩放的比较区域。
pub fn region_around(p: Point, w: i32, h: i32) -> Rect {
    let k = (h as f64 / 1080.0).max(1.0);
    let (hw, hh) = ((HALF_W as f64 * k) as i32, (HALF_H as f64 * k) as i32);
    Rect::new(p.x - hw, p.y - hh, hw * 2, hh * 2).intersect(&Rect::new(0, 0, w, h))
}

/// 坐标为图内像素（全屏图即屏幕像素减原点）。
pub fn check(old: &Gray, new: &Gray, p: Point, radius: i32) -> Verdict {
    if old.w != new.w || old.h != new.h {
        return Verdict::Changed;
    }
    let r = region_around(p, old.w, old.h).intersect(&old.bounds());
    if r.w < 8 || r.h < 8 {
        return Verdict::Same;
    }
    let outer = diff_ratio(old, new, r, 0, 0, 1, 1.0);
    if outer <= CHANGED && lost_edges(old, new, r) <= 0.4 {
        return Verdict::Same;
    }
    // 只有周围变了（相邻行高亮、悬停效果），目标本身原样 → 仍然是它
    let inner = Rect::new(p.x - 16, p.y - 9, 32, 18).intersect(&old.bounds());
    if outer <= 0.45 && inner.w > 8 && inner.h > 8 && textured(old, inner) && diff_ratio(old, new, inner, 0, 0, 1, 1.0) <= 0.01 {
        return Verdict::Same;
    }
    if !textured(old, r) {
        return Verdict::Changed;
    }
    // 粗搜（隔点采样）→ 精确复核；要求匹配位置唯一
    let dx_range = (-radius).max(-r.x)..=radius.min(old.w - r.right());
    let dy_range = (-radius).max(-r.y)..=radius.min(old.h - r.bottom());
    let mut hits: Vec<(f64, i32, i32)> = Vec::new();
    for dy in dy_range {
        for dx in dx_range.clone() {
            // 三个探针像素先排除绝大多数位置
            let probe = |fx: i32, fy: i32| {
                let (x, y) = (r.x + r.w * fx / 4, r.y + r.h * fy / 4);
                (old.at(x, y) - new.at(x + dx, y + dy)).abs() <= PIXEL_DIFF
            };
            if !(probe(2, 2) && probe(1, 1) && probe(3, 3)) {
                continue;
            }
            if diff_ratio(old, new, r, dx, dy, 3, MATCHED * 2.0) > MATCHED * 2.0 {
                continue;
            }
            let full = diff_ratio(old, new, r, dx, dy, 1, MATCHED);
            if full <= MATCHED {
                hits.push((full, dx, dy));
                if hits.len() > 400 {
                    return Verdict::Changed;
                }
            }
        }
    }
    let Some(&best) = hits.iter().min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| (a.1.abs() + a.2.abs()).cmp(&(b.1.abs() + b.2.abs())))) else {
        return Verdict::Changed;
    };
    // 另一处同样像（例如重复的列表行）→ 有歧义，不猜
    let ambiguous = hits.iter().any(|h| ((h.1 - best.1).abs() > 6 || (h.2 - best.2).abs() > 6) && h.0 <= best.0 + 0.01);
    if ambiguous { Verdict::Changed } else { Verdict::Moved { dx: best.1, dy: best.2 } }
}

/// 点击之后目标附近是否有任何反应。
pub fn reacted(old: &Gray, new: &Gray, p: Point) -> bool {
    if old.w != new.w || old.h != new.h {
        return true;
    }
    let r = region_around(p, old.w, old.h);
    let wide = Rect::new(r.x - r.w, r.y - r.h, r.w * 3, r.h * 3).intersect(&old.bounds());
    diff_ratio(old, new, wide, 0, 0, 1, 1.0) > 0.002
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(shift: i32) -> Gray {
        let (w, h) = (640, 400);
        let mut data = vec![230u8; (w * h) as usize];
        // 一个带“文字”条纹的按钮
        for y in 180..204 {
            for x in 300..372 {
                let v = if (x * 7 + y * 3) % 11 < 4 || (x - 300) % 13 == 0 { 40 } else { 160 };
                data[((y + shift) * w + x) as usize] = v;
            }
        }
        Gray { w, h, data }
    }

    #[test]
    fn follows_a_scrolled_target() {
        let a = scene(0);
        assert_eq!(check(&a, &a, Point { x: 336, y: 192 }, 120), Verdict::Same);
        assert_eq!(check(&a, &scene(40), Point { x: 336, y: 192 }, 120), Verdict::Moved { dx: 0, dy: 40 });
    }

    #[test]
    fn refuses_a_low_contrast_popup() {
        let a = scene(0);
        let mut b = scene(0);
        // 与背景只差 18 级亮度的纯色弹窗盖住了按钮
        for y in 100..300 {
            for x in 200..460 {
                b.data[(y * 640 + x) as usize] = 248;
            }
        }
        assert_eq!(check(&a, &b, Point { x: 336, y: 192 }, 120), Verdict::Changed);
    }

    #[test]
    fn refuses_a_replaced_target() {
        let a = scene(0);
        let mut b = scene(0);
        b.data.iter_mut().for_each(|v| *v = 90);
        assert_eq!(check(&a, &b, Point { x: 336, y: 192 }, 120), Verdict::Changed);
    }
}
