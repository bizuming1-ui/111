//! 模型坐标空间：原图像素 W×H（默认）或 0-1000 归一化（旧行为，可选回退）。
//! 所有“模型坐标 ⇄ 屏幕物理像素”的换算都只走这里。
use crate::geom::{Point, Rect, norm_to_px, px_to_norm};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Space {
    /// 原图像素：x ∈ [0, W-1]，y ∈ [0, H-1]，W×H = 主屏物理分辨率
    #[default]
    Pixel,
    /// 0-1000 归一化
    Norm,
}

/// 放大图画布左侧与顶部刻度留白（像素）
pub const ZOOM_LEFT: i32 = 46;
pub const ZOOM_TOP: i32 = 24;

/// 放大图的缩放倍数（生成放大图与反算坐标共用）。上限使整张放大图（含刻度）落在上传像素预算内，不被服务端二次缩小。
pub fn zoom_scale(region: Rect) -> f64 {
    4f64.min(1450.0 / region.w.max(1) as f64).min(1100.0 / region.h.max(1) as f64)
}

/// 越界容差（像素）：模型偶尔贴边给出 W 或 H
const SLACK: f64 = 5.0;

impl Space {
    pub fn parse(s: &str) -> Self {
        if s.eq_ignore_ascii_case("norm") { Space::Norm } else { Space::Pixel }
    }

    /// 模型坐标是否落在屏幕范围内
    pub fn in_range(self, screen: Rect, x: f64, y: f64) -> bool {
        let (w, h) = match self {
            Space::Pixel => (screen.w as f64, screen.h as f64),
            Space::Norm => (1000.0, 1000.0),
        };
        x.is_finite() && y.is_finite() && (-SLACK..=w + SLACK).contains(&x) && (-SLACK..=h + SLACK).contains(&y)
    }

    pub fn range_error(self, screen: Rect, x: f64, y: f64) -> String {
        match self {
            Space::Pixel => format!("Coordinates ({x}, {y}) are outside the {}x{} screenshot; give pixels of the original image", screen.w, screen.h),
            Space::Norm => format!("Coordinates ({x}, {y}) are outside 0-1000; give normalized 0-1000 values, not pixels"),
        }
    }

    /// 模型坐标 → 屏幕物理像素（夹在屏幕内）
    pub fn to_screen(self, screen: Rect, x: f64, y: f64) -> Point {
        match self {
            Space::Pixel => {
                let f = |v: f64, origin: i32, len: i32| origin + (v.round().clamp(0.0, (len - 1).max(0) as f64) as i32);
                Point { x: f(x, screen.x, screen.w), y: f(y, screen.y, screen.h) }
            }
            Space::Norm => norm_to_px(screen, x, y),
        }
    }

    /// 屏幕物理像素 → 模型坐标
    pub fn from_screen(self, screen: Rect, p: Point) -> (f64, f64) {
        match self {
            Space::Pixel => ((p.x - screen.x) as f64, (p.y - screen.y) as f64),
            Space::Norm => px_to_norm(screen, p),
        }
    }

    /// 带 `view="zoom"` 的坐标 → 屏幕像素。
    /// 像素模式下刻度标的就是全屏像素：落在放大区域内按全屏像素理解；否则按放大图自身像素反算。
    pub fn zoom_point(self, screen: Rect, region: Rect, x: f64, y: f64) -> Point {
        match self {
            // 模型看到的是带刻度留白的整张放大图：0-1000 按整张图换算，再扣掉留白
            Space::Norm => {
                let scale = zoom_scale(region);
                let f = |v: f64, pad: i32, origin: i32, len: i32| {
                    let canvas = (len as f64 * scale) as i32 + pad;
                    origin + (((v.clamp(0.0, 1000.0) / 1000.0 * canvas as f64 - pad as f64) / scale).floor() as i32).clamp(0, (len - 1).max(0))
                };
                Point { x: f(x, ZOOM_LEFT, region.x, region.w), y: f(y, ZOOM_TOP, region.y, region.h) }
            }
            Space::Pixel => {
                let full = self.to_screen(screen, x, y);
                if region.contains(full) && self.in_range(screen, x, y) {
                    return full;
                }
                let scale = zoom_scale(region);
                let f = |v: f64, pad: i32, origin: i32, len: i32| origin + (((v - pad as f64) / scale).floor() as i32).clamp(0, (len - 1).max(0));
                Point { x: f(x, ZOOM_LEFT, region.x, region.w), y: f(y, ZOOM_TOP, region.y, region.h) }
            }
        }
    }
}

/// 校准图上红色方块的中心（屏幕尺寸内固定的非对称位置）
pub fn calibration_target(screen: Rect) -> Point {
    Point { x: screen.w * 73 / 100, y: screen.h * 31 / 100 }
}

/// 模型给出的坐标与校准目标相差多少像素
pub fn calibration_error(space: Space, screen: Rect, x: f64, y: f64) -> f64 {
    if !space.in_range(screen, x, y) {
        return f64::INFINITY;
    }
    let (p, t) = (space.to_screen(screen, x, y), calibration_target(screen));
    (((p.x - t.x) as f64).powi(2) + ((p.y - t.y) as f64).powi(2)).sqrt()
}

/// 误差在这个范围内视为坐标系一致（方块半径量级）
pub fn calibration_limit(screen: Rect) -> f64 {
    (screen.h as f64 * 0.025).max(20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_space_is_identity_for_every_screen_pixel() {
        for (w, h) in [(1366, 768), (1920, 1080), (2560, 1440), (3840, 2160)] {
            let s = Rect::new(0, 0, w, h);
            for x in 0..w {
                let p = Space::Pixel.to_screen(s, x as f64, (x % h) as f64);
                assert_eq!((p.x, p.y), (x, x % h));
                assert_eq!(Space::Pixel.from_screen(s, p), (x as f64, (x % h) as f64));
            }
        }
    }

    #[test]
    fn ranges_and_clamping() {
        let s = Rect::new(0, 0, 1920, 1080);
        assert!(Space::Pixel.in_range(s, 1919.0, 1079.0) && Space::Pixel.in_range(s, 1920.0, 1080.0));
        assert!(!Space::Pixel.in_range(s, 1930.0, 10.0) && !Space::Norm.in_range(s, 1200.0, 10.0));
        assert_eq!(Space::Pixel.to_screen(s, 1922.0, -3.0), Point { x: 1919, y: 0 });
        assert_eq!(Space::Norm.to_screen(s, 1000.0, 1000.0), Point { x: 1919, y: 1079 });
    }

    #[test]
    fn zoom_accepts_full_screen_or_zoom_image_pixels() {
        let s = Rect::new(0, 0, 1920, 1080);
        let region = Rect::new(1000, 500, 200, 100);
        assert_eq!(Space::Pixel.zoom_point(s, region, 1100.0, 550.0), Point { x: 1100, y: 550 });
        // 放大 4 倍：图内 (46+400, 24+200) 对应区域内 (100, 50)
        assert_eq!(Space::Pixel.zoom_point(s, region, 446.0, 224.0), Point { x: 1100, y: 550 });
        assert_eq!(Space::Norm.zoom_point(s, region, 0.0, 0.0), Point { x: 1000, y: 500 });
        // 4 倍放大图 846×424（含 46/24 留白）：区域内 (100, 50) 在图内 (446, 224)
        assert_eq!(Space::Norm.zoom_point(s, region, 446.0 / 846.0 * 1000.0 + 0.1, 224.0 / 424.0 * 1000.0 + 0.1), Point { x: 1100, y: 550 });
        assert_eq!(Space::Norm.zoom_point(s, region, 1000.0, 1000.0), Point { x: 1199, y: 599 });
    }
}
