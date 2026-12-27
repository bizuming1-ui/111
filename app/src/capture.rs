//! 主屏截取：DXGI 桌面复制（只在画面变化时拷贝，连续取帧快得多），任何异常都回退 GDI。
//! 安全措施：首帧与 GDI 逐像素对照；旋转屏、尺寸不符、设备丢失一律走原路径。
use crate::win::{self, Frame, R};
use nimbus_core::geom::Rect;
use nimbus_core::image::blank_ratio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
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

/// 设置项 `capture: "gdi"` 时完全不用 DXGI。
pub fn force_gdi(on: bool) {
    GDI_ONLY.store(on, Ordering::Relaxed);
}

struct Duplicator {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    duplication: IDXGIOutputDuplication,
    staging: Option<ID3D11Texture2D>,
    last: Frame,
    /// 上一块缓冲：没有人再持有时直接复用，避免每帧重新分配整屏内存
    spare: Arc<Vec<u8>>,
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
            let mut me = Duplicator { device, context: context?, duplication, staging: None, last: Frame { w: screen.w, h: screen.h, bgra: Default::default() }, spare: Default::default() };
            // 第一张“真实”的桌面图像：只有鼠标更新、纹理还是空白的帧不算
            let start = Instant::now();
            let mut repainted = false;
            while start.elapsed() < FIRST_FRAME_WAIT {
                me.update(100).map_err(|e| why("first frame", e)).ok()?;
                if !me.last.bgra.is_empty() {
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
            let first = self.last.bgra.is_empty();
            let presented = info.LastPresentTime != 0;
            let result = match resource.as_ref() {
                Some(r) if presented || first => self.copy(r).map(|()| {
                    if first && !presented && blank_ratio(&self.last.bgra) > 0.999 {
                        self.last.bgra = Default::default();
                    } else {
                        GENERATION.fetch_add(1, Ordering::SeqCst);
                    }
                }),
                _ => Ok(()),
            };
            let _ = self.duplication.ReleaseFrame();
            result
        }
    }

    unsafe fn copy(&mut self, resource: &IDXGIResource) -> R<()> {
        unsafe {
            let texture: ID3D11Texture2D = resource.cast().map_err(|e| e.to_string())?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            let (w, h) = (desc.Width as i32, desc.Height as i32);
            if (w, h) != (self.last.w, self.last.h) {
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
            }
            let staging = self.staging.as_ref().ok_or("no staging texture")?;
            self.context.CopyResource(staging, &texture);
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            self.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(|e| e.to_string())?;
            let row = w as usize * 4;
            // 旧帧可能还被录像、复核持有：换到空闲缓冲上写
            std::mem::swap(&mut self.last.bgra, &mut self.spare);
            if Arc::get_mut(&mut self.last.bgra).is_none() {
                self.last.bgra = Default::default();
            }
            let bytes = Arc::make_mut(&mut self.last.bgra);
            bytes.resize(row * h as usize, 0);
            for (y, line) in bytes.chunks_exact_mut(row).enumerate() {
                std::ptr::copy_nonoverlapping((map.pData as *const u8).add(y * map.RowPitch as usize), line.as_mut_ptr(), row);
            }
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
        let ratio = mismatch(&dup.last, &reference);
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
    save_bmp(&dir.join("dxgi.bmp"), &dup.last);
    save_bmp(&dir.join("gdi.bmp"), &reference);
    Err(format!(
        "{:.1}% of sampled pixels differ after 3 attempts (limit {:.0}%); {}x{}; black pixels DXGI {:.1}% / GDI {:.1}%; images saved in {}",
        ratio * 100.0,
        LIMIT * 100.0,
        screen.w,
        screen.h,
        blank_ratio(&dup.last.bgra) * 100.0,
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
    if s.dup.as_ref().is_some_and(|d| (d.last.w, d.last.h) != (screen.w, screen.h)) {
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
    Some(dup.last.clone())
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
