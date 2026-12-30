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

fn luma(p: &[u8]) -> u8 {
    ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8
}

#[derive(Clone)]
pub struct Gray {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}

impl Gray {
    pub fn from_bgra(w: i32, h: i32, bgra: &[u8]) -> Self {
        let data = bgra.chunks_exact(4).map(luma).collect();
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
    region_around_scaled(p, w, h, h)
}

fn region_around_scaled(p: Point, w: i32, h: i32, screen_h: i32) -> Rect {
    let k = (screen_h as f64 / 1080.0).max(1.0);
    let (hw, hh) = ((HALF_W as f64 * k) as i32, (HALF_H as f64 * k) as i32);
    Rect::new(p.x - hw, p.y - hh, hw * 2, hh * 2).intersect(&Rect::new(0, 0, w, h))
}

/// 坐标为图内像素（全屏图即屏幕像素减原点）。
pub fn check(old: &Gray, new: &Gray, p: Point, radius: i32) -> Verdict {
    check_scaled(old, new, p, radius, old.h)
}

/// `screen_h` 决定比较区域的缩放；对裁出的局部图仍传整屏高度。
fn check_scaled(old: &Gray, new: &Gray, p: Point, radius: i32, screen_h: i32) -> Verdict {
    if old.w != new.w || old.h != new.h {
        return Verdict::Changed;
    }
    let r = region_around_scaled(p, old.w, old.h, screen_h).intersect(&old.bounds());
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
    reacted_scaled(old, new, p, old.h)
}

fn reacted_scaled(old: &Gray, new: &Gray, p: Point, screen_h: i32) -> bool {
    if old.w != new.w || old.h != new.h {
        return true;
    }
    let r = region_around_scaled(p, old.w, old.h, screen_h);
    let wide = Rect::new(r.x - r.w, r.y - r.h, r.w * 3, r.h * 3).intersect(&old.bounds());
    diff_ratio(old, new, wide, 0, 0, 1, 1.0) > 0.002
}

/// 从整屏 BGRA 里只把 `r` 这一块转成灰度。
fn gray_rect(w: i32, bgra: &[u8], r: Rect) -> Gray {
    let mut data = Vec::with_capacity((r.w * r.h) as usize);
    for y in r.y..r.bottom() {
        let from = ((y * w + r.x) * 4) as usize;
        data.extend(bgra[from..from + (r.w * 4) as usize].chunks_exact(4).map(luma));
    }
    Gray { w: r.w, h: r.h, data }
}

/// 与 `check` 结果相同，但只处理搜索半径能碰到的那一块，不再每次把两张整屏转灰度。
pub fn check_bgra((w, h): (i32, i32), old: &[u8], new: &[u8], p: Point, radius: i32) -> Verdict {
    let r = region_around(p, w, h);
    if r.w < 8 || r.h < 8 {
        return Verdict::Same;
    }
    let window = Rect::new(r.x - radius, r.y - radius, r.w + 2 * radius, r.h + 2 * radius).intersect(&Rect::new(0, 0, w, h));
    let at = Point { x: p.x - window.x, y: p.y - window.y };
    check_scaled(&gray_rect(w, old, window), &gray_rect(w, new, window), at, radius, h)
}

/// 与 `reacted` 结果相同，同样只处理目标周围。
pub fn reacted_bgra((w, h): (i32, i32), old: &[u8], new: &[u8], p: Point) -> bool {
    let r = region_around(p, w, h);
    let window = Rect::new(r.x - r.w, r.y - r.h, r.w * 3, r.h * 3).intersect(&Rect::new(0, 0, w, h));
    if window.w <= 0 || window.h <= 0 {
        return false;
    }
    let at = Point { x: p.x - window.x, y: p.y - window.y };
    reacted_scaled(&gray_rect(w, old, window), &gray_rect(w, new, window), at, h)
}

// ── 只抓目标周围一小块（连点快速通道） ──

/// `reacted_bgra` 会读到的屏幕区域（复核区域 `region_around` 的 3×3 倍）。
/// 按下前只抓这一块，之后的复核与“有没有反应”判断都够用。
pub fn reaction_area(p: Point, w: i32, h: i32) -> Rect {
    let r = region_around(p, w, h);
    Rect::new(r.x - r.w, r.y - r.h, r.w * 3, r.h * 3).intersect(&Rect::new(0, 0, w, h))
}

/// 与 `check_bgra(…, radius = 0)` 结论相同；新画面只需是覆盖目标周围的一块 `patch`（它在屏幕上的位置是 `area`）。
/// `area` 盖不住复核区域时按“变了”处理，绝不放行没看过的像素。
pub fn check_patch((w, h): (i32, i32), old: &[u8], patch: &[u8], area: Rect, p: Point) -> Verdict {
    let r = region_around(p, w, h);
    if r.w < 8 || r.h < 8 {
        return Verdict::Same;
    }
    if r.intersect(&area) != r || patch.len() < (area.w * area.h * 4) as usize {
        return Verdict::Changed;
    }
    let local = Rect::new(r.x - area.x, r.y - area.y, r.w, r.h);
    let at = Point { x: p.x - r.x, y: p.y - r.y };
    check_scaled(&gray_rect(w, old, r), &gray_rect(area.w, patch, local), at, 0, h)
}

/// 与 `reacted_bgra` 结论相同；按下前画面只保留了 `area` 这一块，`new` 是整屏。
pub fn reacted_patch((w, h): (i32, i32), before: &[u8], area: Rect, new: &[u8], p: Point) -> bool {
    let window = reaction_area(p, w, h);
    if window.w <= 0 || window.h <= 0 {
        return false;
    }
    if window.intersect(&area) != window {
        return true;
    }
    let local = Rect::new(window.x - area.x, window.y - area.y, window.w, window.h);
    let at = Point { x: p.x - window.x, y: p.y - window.y };
    reacted_scaled(&gray_rect(area.w, before, local), &gray_rect(w, new, window), at, h)
}

#[cfg(test)]
mod patch_tests {
    use super::*;

    fn picture(seed: usize, w: i32, h: i32, shift: i32) -> Vec<u8> {
        (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .flat_map(|(x, y)| {
                let yy = (y - shift).rem_euclid(h);
                let v = (((x / 7) as usize * 31 + (yy / 5) as usize * 17 + seed).wrapping_mul(2_654_435_761) >> 9) as u8;
                [v, v, v, 255]
            })
            .collect()
    }

    fn crop(full: &[u8], w: i32, r: Rect) -> Vec<u8> {
        (r.y..r.bottom()).flat_map(|y| full[((y * w + r.x) * 4) as usize..((y * w + r.right()) * 4) as usize].iter().copied()).collect()
    }

    /// 小块复核与整屏复核逐点一致：1080p / 4K 缩放、屏幕四角、换内容、轻微平移。
    #[test]
    fn small_capture_gives_the_same_verdicts_as_the_full_frame() {
        for (w, h) in [(1280, 1080), (1000, 2160)] {
            let old = picture(1, w, h, 0);
            for new in [old.clone(), picture(1, w, h, 3), picture(1, w, h, 40), picture(9, w, h, 0)] {
                for (x, y) in [(640, 700), (0, 0), (w - 1, h - 1), (3, h - 2), (500, 5)] {
                    let p = Point { x, y };
                    let area = reaction_area(p, w, h);
                    let patch = crop(&new, w, area);
                    assert_eq!(check_patch((w, h), &old, &patch, area, p), check_bgra((w, h), &old, &new, p, 0), "check {x},{y}");
                    let before = crop(&old, w, area);
                    assert_eq!(reacted_patch((w, h), &before, area, &new, p), reacted_bgra((w, h), &old, &new, p), "react {x},{y}");
                }
            }
        }
    }

    #[test]
    fn a_patch_that_misses_the_target_is_never_accepted() {
        let old = picture(1, 640, 480, 0);
        let area = Rect::new(0, 0, 50, 50);
        assert_eq!(check_patch((640, 480), &old, &crop(&old, 640, area), area, Point { x: 300, y: 300 }), Verdict::Changed);
    }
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

    fn screen(seed: usize, w: i32, h: i32, shift: i32) -> Vec<u8> {
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let yy = (y - shift).rem_euclid(h);
                let v = (((x / 7) as usize * 31 + (yy / 5) as usize * 17 + seed) * 2_654_435_761 >> 9) as u8;
                out.extend([v, v, v, 255]);
            }
        }
        out
    }

    /// 只看局部与看整屏的结论必须一致（含屏幕边缘、屏幕外、平移、换内容）。
    #[test]
    fn cropped_checks_equal_full_frame_checks() {
        let (w, h) = (1280, 1440);
        let a = screen(1, w, h, 0);
        let frames = [a.clone(), screen(1, w, h, 40), screen(1, w, h, -90), screen(9, w, h, 0)];
        for b in &frames {
            let (ga, gb) = (Gray::from_bgra(w, h, &a), Gray::from_bgra(w, h, b));
            for (x, y) in [(640, 700), (3, 3), (1278, 1438), (60, 1400), (1250, 20), (0, 700), (-30, 50)] {
                let p = Point { x, y };
                for radius in [0, 260] {
                    assert_eq!(check(&ga, &gb, p, radius), check_bgra((w, h), &a, b, p, radius), "{x},{y} r{radius}");
                }
                if (0..w).contains(&x) && (0..h).contains(&y) {
                    assert_eq!(reacted(&ga, &gb, p), reacted_bgra((w, h), &a, b, p), "reacted {x},{y}");
                }
            }
        }
    }

    /// cargo test --release -p nimbus-core bench_ -- --ignored --nocapture
    #[test]
    #[ignore]
    fn bench_verify() {
        let (w, h) = (2560, 1600);
        let a = screen(1, w, h, 0);
        let b = a.clone();
        let p = Point { x: 1200, y: 800 };
        let t = std::time::Instant::now();
        for _ in 0..40 {
            std::hint::black_box(check(&Gray::from_bgra(w, h, std::hint::black_box(&a)), &Gray::from_bgra(w, h, &b), p, 260));
        }
        let full = t.elapsed() / 40;
        let t = std::time::Instant::now();
        for _ in 0..40 {
            std::hint::black_box(check_bgra((w, h), std::hint::black_box(&a), &b, p, 260));
        }
        println!("click verify {w}x{h}: full frame {full:?}, cropped {:?}", t.elapsed() / 40);
    }
}
