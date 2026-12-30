//! 增量截屏：只把桌面上变化过的矩形拷进内存镜像，而不是每帧整屏复制。
//! 纯内存逻辑（Windows 端的 DXGI 只负责给出变化矩形与映射指针），可在任何系统上测试。
use crate::geom::Rect;
use std::sync::Arc;

/// 矩形太多时逐块拷贝不划算
const MAX_RECTS: usize = 64;

/// 一组变化区域；太碎或太大时直接记为“整屏”。
#[derive(Clone, Default, Debug)]
pub struct Damage {
    rects: Vec<Rect>,
    full: bool,
}

impl Damage {
    pub fn full() -> Self {
        Damage { rects: Vec::new(), full: true }
    }
    pub fn is_full(&self) -> bool {
        self.full
    }
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }
    pub fn clear(&mut self) {
        self.rects.clear();
        self.full = false;
    }
    fn set_full(&mut self) {
        self.rects.clear();
        self.full = true;
    }
    /// 加入一个矩形（裁进 `bounds`）。累计面积超过六成就按整屏处理。
    pub fn add(&mut self, r: Rect, bounds: Rect) {
        let r = r.intersect(&bounds);
        if self.full || r.w <= 0 || r.h <= 0 || self.rects.iter().any(|o| o.intersect(&r) == r) {
            return;
        }
        self.rects.retain(|o| o.intersect(&r) != *o);
        self.rects.push(r);
        let area: i64 = self.rects.iter().map(Rect::area).sum();
        if self.rects.len() > MAX_RECTS || area * 10 > bounds.area() * 6 {
            self.set_full();
        }
    }
    pub fn merge(&mut self, other: &Damage, bounds: Rect) {
        if other.full {
            self.set_full();
        }
        for r in &other.rects {
            self.add(*r, bounds);
        }
    }
}

/// 把 `src`（行距 `pitch` 字节）里的变化区域拷进紧密排列的 `dst`。
fn copy(src: &[u8], pitch: usize, dst: &mut [u8], w: usize, h: usize, damage: &Damage) {
    let row = w * 4;
    if damage.full {
        for y in 0..h {
            dst[y * row..(y + 1) * row].copy_from_slice(&src[y * pitch..y * pitch + row]);
        }
        return;
    }
    for r in &damage.rects {
        let (x, n) = (r.x as usize * 4, r.w as usize * 4);
        for y in r.y as usize..r.bottom() as usize {
            dst[y * row + x..y * row + x + n].copy_from_slice(&src[y * pitch + x..y * pitch + x + n]);
        }
    }
}

/// 屏幕镜像（双缓冲）。别人还持有当前帧时换到备用缓冲上写，备用缓冲补齐它落后的区域。
pub struct Mirror {
    w: usize,
    h: usize,
    current: Arc<Vec<u8>>,
    spare: Arc<Vec<u8>>,
    /// 备用缓冲比当前帧落后的区域
    stale: Damage,
}

impl Mirror {
    pub fn new(w: usize, h: usize) -> Self {
        Mirror { w, h, current: Default::default(), spare: Default::default(), stale: Damage::full() }
    }
    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w as i32, self.h as i32)
    }
    pub fn is_empty(&self) -> bool {
        self.current.is_empty()
    }
    pub fn frame(&self) -> Arc<Vec<u8>> {
        self.current.clone()
    }
    pub fn pixels(&self) -> &[u8] {
        &self.current
    }
    pub fn reset(&mut self) {
        *self = Mirror::new(self.w, self.h);
    }

    /// `src` 是最新的整屏映射；`damage` 是自上次调用以来变化的区域（`src` 里只需这些区域有效）。
    /// 镜像还是空的时，`damage` 必须是整屏。
    pub fn apply(&mut self, src: &[u8], pitch: usize, damage: &Damage) {
        let len = self.w * self.h * 4;
        assert!(pitch >= self.w * 4 && src.len() >= pitch * (self.h.saturating_sub(1)) + self.w * 4);
        assert!(damage.full || !self.current.is_empty(), "first frame must be full");
        // 没人持有当前帧：原地更新
        if self.current.len() == len
            && let Some(buf) = Arc::get_mut(&mut self.current)
        {
            copy(src, pitch, buf, self.w, self.h, damage);
            let bounds = self.bounds();
            self.stale.merge(damage, bounds);
            return;
        }
        let bounds = self.bounds();
        let mut todo = damage.clone();
        if Arc::get_mut(&mut self.spare).is_none_or(|b| b.len() != len) {
            self.spare = Arc::new(vec![0; len]);
            self.stale = Damage::full();
        }
        let buf = Arc::get_mut(&mut self.spare).expect("spare is exclusively owned");
        if !damage.full {
            // 先把备用缓冲落后的部分从当前帧补齐（当前帧只读，仍可被别人持有）
            copy(&self.current, self.w * 4, buf, self.w, self.h, &self.stale);
        }
        todo.merge(&Damage::default(), bounds);
        copy(src, pitch, buf, self.w, self.h, &todo);
        std::mem::swap(&mut self.current, &mut self.spare);
        self.stale = damage.clone();
    }

    /// 自检：`src` 是整屏最新画面，变化区域之外必须与镜像完全一致，否则说明变化矩形漏报了。
    pub fn matches_outside(&self, src: &[u8], pitch: usize, damage: &Damage) -> bool {
        if damage.full || self.current.is_empty() {
            return true;
        }
        let row = self.w * 4;
        let mut spans: Vec<(usize, usize)> = Vec::new();
        (0..self.h).all(|y| {
            spans.clear();
            spans.extend(damage.rects.iter().filter(|r| (r.y..r.bottom()).contains(&(y as i32))).map(|r| (r.x as usize * 4, r.right() as usize * 4)));
            spans.sort_unstable();
            let (a, b) = (&src[y * pitch..y * pitch + row], &self.current[y * row..(y + 1) * row]);
            let mut at = 0;
            for &(from, to) in &spans {
                if from > at && a[at..from] != b[at..from] {
                    return false;
                }
                at = at.max(to);
            }
            a[at..] == b[at..]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rng(seed: &mut u64) -> usize {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        (*seed >> 8) as usize
    }

    /// 模拟桌面随机变化、消费者随机持有旧帧：镜像必须始终等于桌面，被持有的旧帧一个字节都不变。
    #[test]
    fn mirror_equals_the_desktop_no_matter_who_holds_old_frames() {
        let (w, h, pitch) = (97usize, 61usize, 97 * 4 + 12);
        let bounds = Rect::new(0, 0, w as i32, h as i32);
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut desktop = vec![0u8; pitch * h];
        let mut mirror = Mirror::new(w, h);
        mirror.apply(&desktop, pitch, &Damage::full());
        let mut held: Vec<(Arc<Vec<u8>>, Vec<u8>)> = Vec::new();
        for step in 0..3000 {
            let mut damage = Damage::default();
            for _ in 0..rng(&mut seed) % 4 {
                let r = Rect::new((rng(&mut seed) % w) as i32, (rng(&mut seed) % h) as i32, 1 + (rng(&mut seed) % 30) as i32, 1 + (rng(&mut seed) % 20) as i32);
                let c = r.intersect(&bounds);
                for y in c.y..c.bottom() {
                    for x in c.x..c.right() {
                        desktop[y as usize * pitch + x as usize * 4] = rng(&mut seed) as u8;
                    }
                }
                damage.add(r, bounds);
            }
            assert!(mirror.matches_outside(&desktop, pitch, &damage), "step {step}");
            mirror.apply(&desktop, pitch, &damage);
            let want: Vec<u8> = (0..h).flat_map(|y| desktop[y * pitch..y * pitch + w * 4].to_vec()).collect();
            assert!(mirror.pixels() == want, "mirror differs at step {step}");
            match rng(&mut seed) % 5 {
                0 | 1 => held.push((mirror.frame(), want)),
                2 => held.clear(),
                _ => {}
            }
            if held.len() > 3 {
                held.remove(0);
            }
            assert!(held.iter().all(|(f, copy)| f.as_slice() == copy.as_slice()), "a held frame was modified at step {step}");
        }
    }

    #[test]
    fn audit_catches_a_change_the_dirty_rects_missed() {
        let mut desktop = vec![0u8; 40 * 30 * 4];
        let mut mirror = Mirror::new(40, 30);
        mirror.apply(&desktop, 160, &Damage::full());
        let bounds = Rect::new(0, 0, 40, 30);
        let mut damage = Damage::default();
        damage.add(Rect::new(2, 2, 5, 5), bounds);
        desktop[(3 * 40 + 3) * 4] = 9;
        assert!(mirror.matches_outside(&desktop, 160, &damage));
        desktop[(20 * 40 + 30) * 4] = 9;
        assert!(!mirror.matches_outside(&desktop, 160, &damage));
    }

    #[test]
    fn large_or_fragmented_damage_becomes_a_full_copy() {
        let bounds = Rect::new(0, 0, 100, 100);
        let mut d = Damage::default();
        d.add(Rect::new(0, 0, 100, 70), bounds);
        assert!(d.is_full());
        let mut d = Damage::default();
        for i in 0..=MAX_RECTS as i32 {
            d.add(Rect::new(i % 50 * 2, i / 50 * 2, 1, 1), bounds);
        }
        assert!(d.is_full());
    }
}
