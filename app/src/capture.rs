//! 主屏截取：DXGI 桌面复制（只在画面变化时拷贝，连续取帧快得多），任何异常都回退 GDI。
//! 安全措施：首帧与 GDI 逐像素对照；旋转屏、尺寸不符、设备丢失一律走原路径。
use crate::win::{self, Frame, R};
use nimbus_core::geom::Rect;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_MODE_ROTATION_IDENTITY, DXGI_MODE_ROTATION_UNSPECIFIED};
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

static GDI_ONLY: AtomicBool = AtomicBool::new(false);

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
}

#[derive(Default)]
struct Shared {
    dup: Option<Duplicator>,
    retry_at: Option<Instant>,
    failures: u32,
    broken: bool,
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

static SHARED: Mutex<Shared> = Mutex::new(Shared { dup: None, retry_at: None, failures: 0, broken: false });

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
            let mut me = Duplicator { device, context: context?, duplication, staging: None, last: Frame { w: screen.w, h: screen.h, bgra: Vec::new() } };
            // 第一帧可能只含鼠标信息：最多等三次
            for _ in 0..3 {
                me.update(100).map_err(|e| why("first frame", e)).ok()?;
                if !me.last.bgra.is_empty() {
                    return Some(me);
                }
            }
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
            // LastPresentTime == 0 表示只有鼠标动了；但第一帧无论如何都要拷贝
            let result = match resource.as_ref() {
                Some(r) if info.LastPresentTime != 0 || self.last.bgra.is_empty() => self.copy(r),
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
            self.last.bgra.resize(row * h as usize, 0);
            for (y, line) in self.last.bgra.chunks_exact_mut(row).enumerate() {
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

/// DXGI 当前帧；不可用时返回 None。
pub fn duplicated() -> Option<Frame> {
    if GDI_ONLY.load(Ordering::Relaxed) {
        return None;
    }
    let screen = win::screen();
    let mut s = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    if s.broken {
        return None;
    }
    if s.dup.as_ref().is_some_and(|d| (d.last.w, d.last.h) != (screen.w, screen.h)) {
        s.dup = None;
    }
    if s.dup.is_none() {
        if s.retry_at.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        s.retry_at = Some(Instant::now() + Duration::from_secs(2));
        let Some(dup) = Duplicator::new(screen) else {
            // 这台机器上一直建不起来（如混合显卡）就固定走 GDI
            s.failures += 1;
            s.broken = s.failures >= 5;
            return None;
        };
        s.failures = 0;
        // 对照 GDI：全黑、错位等驱动问题直接停用（动画画面容许少量差异）
        if let Ok(reference) = win::capture(screen) && mismatch(&dup.last, &reference) > 0.25 {
            s.broken = true;
            why("compare with GDI", "first frame differs too much");
            return None;
        }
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

/// 当前主屏原始像素。
pub fn screen() -> R<Frame> {
    match duplicated() {
        Some(f) => Ok(f),
        None => win::capture(win::screen()),
    }
}
