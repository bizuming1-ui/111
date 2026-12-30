//! 主屏截取：DXGI 桌面复制（只在画面变化时拷贝，连续取帧快得多），任何异常都回退 GDI。
//! 安全措施：首帧与 GDI 逐像素对照；旋转屏、尺寸不符、设备丢失一律走原路径。
use crate::win::{self, Frame, R};
use nimbus_core::damage::{Damage, Mirror};
use nimbus_core::geom::Rect;
use nimbus_core::image::blank_ratio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
use windows::core::Interface;

static GDI_ONLY: AtomicBool = AtomicBool::new(false);
/// 每拷贝一张新的桌面图像加一；不变就说明屏幕没有任何变化。
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// 首帧与 GDI 允许的最大差异像素占比（保持原值）。
const LIMIT: f64 = 0.25;
/// 连续这么多个新建的复制会话都通不过对照，才认定这台机器的 DXGI 图像不可信。
const REJECT_AFTER: u32 = 3;
const FIRST_FRAME_WAIT: Duration = Duration::from_millis(800);
/// 增量拷贝的自检：开头这么多帧逐帧核对，之后每隔一段时间核对并整屏刷新一次。
const AUDIT_FIRST: u32 = 30;
const AUDIT_EVERY: Duration = Duration::from_secs(2);
/// 自检发现变化矩形漏报（驱动问题）后本次运行一直整屏拷贝
static INCREMENTAL_OFF: AtomicBool = AtomicBool::new(false);
static COPIES_FULL: AtomicU64 = AtomicU64::new(0);
static COPIES_PARTIAL: AtomicU64 = AtomicU64::new(0);

/// 自检与 `bench` 显示：增量截屏是否在工作。
pub fn incremental_report() -> String {
    let state = if INCREMENTAL_OFF.load(Ordering::Relaxed) { "disabled (driver dirty rects failed the audit)" } else if !incremental() { "off (NIMBUS_CAPTURE=full)" } else { "on" };
    format!("{state}; partial {} / full {} frame copies", COPIES_PARTIAL.load(Ordering::Relaxed), COPIES_FULL.load(Ordering::Relaxed))
}

fn incremental() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("NIMBUS_CAPTURE").map_or(true, |v| v != "full")) && !INCREMENTAL_OFF.load(Ordering::Relaxed)
}

/// 设置项 `capture: "gdi"` 时完全不用 DXGI。
pub fn force_gdi(on: bool) {
    GDI_ONLY.store(on, Ordering::Relaxed);
}

struct Duplicator {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    w: i32,
    h: i32,
    /// 内存里的屏幕镜像（双缓冲：旧帧还被别人持有时换一块写）
    mirror: Mirror,
    /// DXGI 变化矩形的接收缓冲
    meta: Vec<u64>,
    audited: u32,
    audited_at: Instant,
}

#[derive(Default)]
struct Shared {
    dup: Option<Duplicator>,
    retry_at: Option<Instant>,
    failures: u32,
    rejected: u32,
}

impl Shared {
    /// 建立失败（锁屏、UAC 安全桌面、独占全屏）只是暂时的：退避重试，不永久放弃。
    fn back_off(&mut self) {
        self.failures += 1;
        let seconds = (2u64 << (self.failures - 1).min(5)).min(60);
        self.retry_at = Some(Instant::now() + Duration::from_secs(seconds));
    }
}

// COM 对象只在持有互斥锁时访问；D3D11 设备以多线程安全方式使用。
unsafe impl Send for Duplicator {}

/// 最近一次 DXGI 建立失败的原因（自检里显示）。
static WHY: Mutex<String> = Mutex::new(String::new());

fn why(step: &str, detail: impl std::fmt::Display) {
    *WHY.lock().unwrap_or_else(|e| e.into_inner()) = format!("{step}: {detail}");
}

pub fn failure() -> String {
    WHY.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

static SHARED: Mutex<Shared> = Mutex::new(Shared { dup: None, retry_at: None, failures: 0, rejected: 0 });

fn primary() -> Option<(IDXGIAdapter1, IDXGIOutput1)> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        for a in 0.. {
            let adapter = factory.EnumAdapters1(a).ok()?;
            for o in 0.. {
                let Ok(output) = adapter.EnumOutputs(o) else { break };
                let Ok(d) = output.GetDesc() else { continue };
                let r = d.DesktopCoordinates;
                if d.AttachedToDesktop.as_bool() && r.left == 0 && r.top == 0 {
                    if d.Rotation != DXGI_MODE_ROTATION_IDENTITY && d.Rotation != DXGI_MODE_ROTATION_UNSPECIFIED {
                        return None;
                    }
                    return Some((adapter, output.cast().ok()?));
                }
            }
        }
        None
    }
}

impl Duplicator {
    fn new(screen: Rect) -> Option<Self> {
        let Some((adapter, output)) = primary() else {
            why("find primary output", "none, or the screen is rotated");
            return None;
        };
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, Default::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context)).map_err(|e| why("D3D11CreateDevice", e)).ok()?;
            let device = device?;
            let duplication = output.DuplicateOutput(&device).map_err(|e| why("DuplicateOutput", e)).ok()?;
            let mut me = Duplicator { device, context: context?, duplication, staging: None, w: screen.w, h: screen.h, mirror: Mirror::new(screen.w as usize, screen.h as usize), meta: Vec::new(), audited: 0, audited_at: Instant::now() };
            // 第一张“真实”的桌面图像：只有鼠标更新、纹理还是空白的帧不算
            let start = Instant::now();
            let mut repainted = false;
            while start.elapsed() < FIRST_FRAME_WAIT {
                me.update(100).map_err(|e| why("first frame", e)).ok()?;
                if !me.mirror.is_empty() {
                    return Some(me);
                }
                if !repainted && start.elapsed() > Duration::from_millis(200) {
                    // 静止的桌面可能一直不呈现：请求各窗口重绘一次
                    let _ = RedrawWindow(None, None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
                    repainted = true;
                }
            }
            why("first frame", "no desktop image within 800 ms (only mouse updates or blank surfaces)");
            None
        }
    }

    fn frame(&self) -> Frame {
        Frame { w: self.w, h: self.h, bgra: self.mirror.frame() }
    }

    /// 有新画面就拷贝；超时表示画面没变，缓存即当前画面。
    fn update(&mut self, wait_ms: u32) -> R<()> {
        unsafe {
            let (mut info, mut resource) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match self.duplication.AcquireNextFrame(wait_ms, &mut info, &mut resource) {
                Ok(()) => {}
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(()),
                Err(e) => return Err(e.to_string()),
            }
            // LastPresentTime == 0 表示只有鼠标动了；第一帧这时可能还是空白纹理
            let first = self.mirror.is_empty();
            let presented = info.LastPresentTime != 0;
            let result = match resource.as_ref() {
                Some(r) if presented || first => {
                    let damage = if first || !incremental() { Damage::full() } else { self.damage(info.TotalMetadataBufferSize) };
                    self.copy(r, damage).map(|()| {
                        if first && !presented && blank_ratio(self.mirror.pixels()) > 0.999 {
                            self.mirror.reset();
                        } else {
                            GENERATION.fetch_add(1, Ordering::SeqCst);
                        }
                    })
                }
                _ => Ok(()),
            };
            let _ = self.duplication.ReleaseFrame();
            result
        }
    }

    /// 本帧相对上一帧变化过的区域（移动目标 + 脏矩形）。取不到时按整屏处理。
    unsafe fn damage(&mut self, bytes: u32) -> Damage {
        if bytes == 0 {
            return Damage::full();
        }
        let bounds = Rect::new(0, 0, self.w, self.h);
        let rect = |r: &RECT| Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
        self.meta.resize((bytes as usize).div_ceil(8), 0);
        let mut damage = Damage::default();
        let mut used = 0u32;
        // SAFETY: 缓冲区至少 `bytes` 字节且按 8 对齐；返回的字节数不超过给定容量
        unsafe {
            let moves = self.meta.as_mut_ptr().cast::<DXGI_OUTDUPL_MOVE_RECT>();
            if self.duplication.GetFrameMoveRects(bytes, moves, &mut used).is_err() || used > bytes {
                return Damage::full();
            }
            for m in std::slice::from_raw_parts(moves, used as usize / size_of::<DXGI_OUTDUPL_MOVE_RECT>()) {
                damage.add(rect(&m.DestinationRect), bounds);
            }
            let dirty = self.meta.as_mut_ptr().cast::<RECT>();
            if self.duplication.GetFrameDirtyRects(bytes, dirty, &mut used).is_err() || used > bytes {
                return Damage::full();
            }
            for r in std::slice::from_raw_parts(dirty, used as usize / size_of::<RECT>()) {
                damage.add(rect(r), bounds);
            }
        }
        damage
    }

    unsafe fn copy(&mut self, resource: &IDXGIResource, mut damage: Damage) -> R<()> {
        unsafe {
            let texture: ID3D11Texture2D = resource.cast().map_err(|e| e.to_string())?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let (w, h) = (desc.Width as i32, desc.Height as i32);
            if (w, h) != (self.w, self.h) {
                return Err("display size changed".into());
            }
            if desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
                return Err(format!("unexpected pixel format {}", desc.Format.0));
            }
            if self.staging.is_none() {
                let staging = D3D11_TEXTURE2D_DESC { Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, MipLevels: 1, ArraySize: 1, ..desc };
                let mut t = None;
                self.device.CreateTexture2D(&staging, None, Some(&mut t)).map_err(|e| e.to_string())?;
                self.staging = t;
                damage = Damage::full();
            }
            let staging = self.staging.as_ref().ok_or("no staging texture")?;
            // 自检帧：整屏拷到 staging，核对变化矩形之外确实没变
            let audit = !damage.is_full() && (self.audited < AUDIT_FIRST || self.audited_at.elapsed() >= AUDIT_EVERY);
            if audit || damage.is_full() {
                self.context.CopyResource(staging, &texture);
            } else {
                // GPU 只搬变化的小块，staging 其余部分保留上一帧内容
                for r in damage.rects() {
                    let region = D3D11_BOX { left: r.x as u32, top: r.y as u32, front: 0, right: r.right() as u32, bottom: r.bottom() as u32, back: 1 };
                    self.context.CopySubresourceRegion(staging, 0, r.x as u32, r.y as u32, 0, &texture, 0, Some(&region));
                }
            }
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(|e| e.to_string())?;
            let pitch = map.RowPitch as usize;
            // SAFETY: 映射区域有 h 行、每行 pitch 字节，Unmap 之前有效
            let src = std::slice::from_raw_parts(map.pData as *const u8, pitch * h as usize);
            if audit {
                if !self.mirror.matches_outside(src, pitch, &damage) {
                    INCREMENTAL_OFF.store(true, Ordering::Relaxed);
                }
                self.audited += 1;
                self.audited_at = Instant::now();
                damage = Damage::full();
            }
            let counter = if damage.is_full() { &COPIES_FULL } else { &COPIES_PARTIAL };
            counter.fetch_add(1, Ordering::Relaxed);
            self.mirror.apply(src, pitch, &damage);
            self.context.Unmap(staging, 0);
            Ok(())
        }
    }
}

/// 抽样比较两帧，返回明显不同的像素比例。
pub fn mismatch(a: &Frame, b: &Frame) -> f64 {
    if a.bgra.len() != b.bgra.len() || a.bgra.is_empty() {
        return 1.0;
    }
    let (mut bad, mut total) = (0usize, 0usize);
    for (p, q) in a.bgra.chunks_exact(4).zip(b.bgra.chunks_exact(4)).step_by(97) {
        total += 1;
        if (0..3).any(|i| p[i].abs_diff(q[i]) > 40) {
            bad += 1;
        }
    }
    bad as f64 / total.max(1) as f64
}

/// 对照失败时把两张图留在本机（不上传），方便定位差异。
fn save_bmp(path: &std::path::Path, f: &Frame) {
    use std::io::Write;
    let size = f.bgra.len() as u32;
    let mut head = Vec::with_capacity(54);
    head.extend_from_slice(b"BM");
    for v in [54 + size, 0, 54, 40, f.w as u32, (-f.h) as u32, 1 | (32 << 16), 0, size, 0, 0, 0, 0] {
        head.extend_from_slice(&v.to_le_bytes());
    }
    if let Ok(mut file) = std::fs::File::create(path) {
        let _ = file.write_all(&head).and_then(|_| file.write_all(&f.bgra));
    }
}

/// 与 GDI 对照（全黑、错位等驱动问题会暴露）。动画画面可能两次抓取之间就变了，最多比三次。
fn agrees_with_gdi(dup: &mut Duplicator, screen: Rect) -> R<()> {
    let mut pair = None;
    for attempt in 0..3 {
        let Ok(reference) = win::capture(screen) else { return Ok(()) };
        dup.update(if attempt == 0 { 0 } else { 60 })?;
        let ratio = mismatch(&dup.frame(), &reference);
        if ratio <= LIMIT {
            return Ok(());
        }
        pair = Some((ratio, reference));
        // 静止桌面不会再呈现新帧，只重比同一张缓存没有意义：请各窗口重绘，拿一张新的桌面图像
        unsafe {
            let _ = RedrawWindow(None, None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    let Some((ratio, reference)) = pair else { return Ok(()) };
    let dir = crate::data_dir().join("dxgi-diag");
    let _ = std::fs::create_dir_all(&dir);
    save_bmp(&dir.join("dxgi.bmp"), &dup.frame());
    save_bmp(&dir.join("gdi.bmp"), &reference);
    Err(format!(
        "{:.1}% of sampled pixels differ after 3 attempts (limit {:.0}%); {}x{}; black pixels DXGI {:.1}% / GDI {:.1}%; images saved in {}",
        ratio * 100.0,
        LIMIT * 100.0,
        screen.w,
        screen.h,
        blank_ratio(dup.mirror.pixels()) * 100.0,
        blank_ratio(&reference.bgra) * 100.0,
        dir.display()
    ))
}

/// DXGI 当前帧；不可用时返回 None。
pub fn duplicated() -> Option<Frame> {
    if GDI_ONLY.load(Ordering::Relaxed) {
        return None;
    }
    let screen = win::screen();
    let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if s.rejected >= REJECT_AFTER {
        return None;
    }
    if s.dup.as_ref().is_some_and(|d| (d.w, d.h) != (screen.w, screen.h)) {
        s.dup = None;
    }
    if s.dup.is_none() {
        if s.retry_at.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        let Some(mut dup) = Duplicator::new(screen) else {
            s.back_off();
            return None;
        };
        if let Err(detail) = agrees_with_gdi(&mut dup, screen) {
            why("compare with GDI", detail);
            s.rejected += 1;
            s.back_off();
            return None;
        }
        (s.failures, s.rejected) = (0, 0);
        GENERATION.fetch_add(1, Ordering::SeqCst);
        s.dup = Some(dup);
    }
    let dup = s.dup.as_mut()?;
    if dup.update(0).is_err() {
        s.dup = None;
        s.retry_at = Some(Instant::now() + Duration::from_millis(500));
        return None;
    }
    Some(dup.frame())
}

/// 收取待处理的桌面更新，返回当前画面代号；代号没变 = 屏幕没变。DXGI 未启用时返回 None。
pub fn poll() -> Option<u64> {
    if GDI_ONLY.load(Ordering::Relaxed) {
        return None;
    }
    let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if s.dup.as_mut()?.update(0).is_err() {
        s.dup = None;
        s.retry_at = Some(Instant::now() + Duration::from_millis(500));
        return None;
    }
    Some(GENERATION.load(Ordering::SeqCst))
}

/// 当前主屏原始像素。
pub fn screen() -> R<Frame> {
    match duplicated() {
        Some(f) => Ok(f),
        None => win::capture(win::screen()),
    }
}
