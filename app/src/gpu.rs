//! GPU 缩放（Linux：app/native/gpu.cpp，Windows：app/native/d3d11.cpp）与性能实测 `nimbus bench`。
//! 只有在本机实测“结果与 CPU 逐字节一致且更快”时才启用 GPU；否则一直走 CPU SIMD。
use nimbus_core::geom::Rect;
use nimbus_core::image;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

unsafe extern "C" {
    fn nb_gpu_init(name: *mut std::ffi::c_char, length: usize) -> std::ffi::c_int;
    fn nb_gpu_resize(src: *const u8, sw: u32, sh: u32, dw: u32, dh: u32, out: *mut u8) -> std::ffi::c_int;
}

struct Verdict {
    name: String,
    cpu: Duration,
    gpu: Option<Duration>,
    identical: bool,
    used: bool,
}

fn device() -> Option<String> {
    let mut name = [0 as std::ffi::c_char; 160];
    // SAFETY: C++ 端保证以 0 结尾且不越界
    (unsafe { nb_gpu_init(name.as_mut_ptr(), name.len()) } == 1).then(|| unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned())
}

fn gpu_resize(src: &[u8], (sw, sh): (usize, usize), (dw, dh): (usize, usize), out: &mut [u8]) -> bool {
    assert!(src.len() >= sw * sh * 4 && out.len() == dw * dh * 4);
    // SAFETY: 长度已核对
    unsafe { nb_gpu_resize(src.as_ptr(), sw as u32, sh as u32, dw as u32, dh as u32, out.as_mut_ptr()) == 1 }
}

fn best(mut f: impl FnMut()) -> Duration {
    (0..6).map(|_| { let t = Instant::now(); f(); t.elapsed() }).min().unwrap_or_default()
}

/// 进程内只实测一次
fn verdict() -> &'static Verdict {
    static V: OnceLock<Verdict> = OnceLock::new();
    V.get_or_init(|| {
        let (sw, sh, dw, dh) = (1600usize, 900usize, 1024usize, 576usize);
        let src: Vec<u8> = (0..sw * sh * 4).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let mut want = Vec::new();
        let cpu = best(|| want = image::resize_cpu(&src, sw, sh, dw, dh));
        let mode = std::env::var("NIMBUS_GPU").unwrap_or_default();
        let none = |name: &str| Verdict { name: name.into(), cpu, gpu: None, identical: false, used: false };
        if mode == "off" {
            return none("disabled (NIMBUS_GPU=off)");
        }
        let Some(name) = device() else { return none("no usable GPU compute device") };
        // 软件渲染器不是 GPU
        let software = ["llvmpipe", "softpipe", "swrast", "basic render"].iter().any(|s| name.to_lowercase().contains(s));
        if software && mode != "force" {
            return none(&format!("{name} (software renderer, not a GPU)"));
        }
        let mut out = vec![0u8; dw * dh * 4];
        let mut ran = true;
        let gpu = best(|| ran &= gpu_resize(&src, (sw, sh), (dw, dh), &mut out));
        let identical = ran && out == want;
        let used = identical && (gpu < cpu || mode == "force");
        Verdict { name, cpu, gpu: ran.then_some(gpu), identical, used }
    })
}

fn accelerate(src: &[u8], from: (usize, usize), to: (usize, usize), out: &mut [u8]) -> bool {
    // 小图上传 / 回读的开销一定大于计算本身
    from.0 * from.1 >= 1_000_000 && verdict().used && gpu_resize(src, from, to, out)
}

/// 启动时挂接；真正的初始化推迟到 `warm` 或第一次缩放大图。
pub fn register() {
    image::set_accelerator(accelerate);
    // WSL2：按 run.sh 的要求选 D3D12 驱动。此时只有主线程；驱动加载完立即撤掉变量，
    // 之后由 Nimbus 打开的程序不会继承它。
    #[cfg(not(windows))]
    if let Ok(driver) = std::env::var("NIMBUS_GALLIUM")
        && std::env::var_os("GALLIUM_DRIVER").is_none()
        && std::env::var("NIMBUS_GPU").as_deref() != Ok("off")
    {
        // SAFETY: 在 main 开头调用，尚未创建任何线程
        unsafe {
            std::env::set_var("GALLIUM_DRIVER", driver);
            std::env::set_var("MESA_D3D12_DEFAULT_ADAPTER_NAME", "AMD");
        }
        let _ = device();
        unsafe {
            std::env::remove_var("GALLIUM_DRIVER");
            std::env::remove_var("MESA_D3D12_DEFAULT_ADAPTER_NAME");
        }
    }
}

/// 启动界面时在后台完成显卡初始化与实测，第一个任务不为它等待。
pub fn warm() {
    std::thread::spawn(|| {
        verdict();
    });
}

#[cfg(windows)]
fn capture_report() -> String {
    format!("\nincremental capture {}", crate::capture::incremental_report())
}
#[cfg(not(windows))]
fn capture_report() -> String {
    String::new()
}

/// `nimbus bench`：在当前显示上实测截屏、缩放、比对、JPEG 与输入延迟。
pub fn bench() -> Result<String, String> {
    use crate::win;
    let screen = win::screen();
    #[cfg(not(windows))]
    win::x()?;
    let mut frame = crate::capture::screen()?;
    // 画面没变时 Windows 的 DXGI 直接复用上一帧，这里量到的是任务里实际的取帧耗时
    let capture = best(|| frame = crate::capture::screen().expect("capture"));
    let patch = best(|| {
        let _ = win::capture(Rect::new(screen.x, screen.y, 320.min(screen.w), 200.min(screen.h)));
    });
    let (w, h) = (frame.w as usize, frame.h as usize);
    let v = verdict();
    let small = best(|| {
        std::hint::black_box(image::resize_cpu(&frame.bgra, w, h, 480, (h * 480 / w).max(1)));
    });
    let other = frame.bgra.as_ref().clone();
    let diff = best(|| {
        std::hint::black_box(image::change_ratio(&frame.bgra, &other, 24));
    });
    let jpeg = best(|| {
        std::hint::black_box(crate::vision::jpeg_bytes(&frame, 85).expect("jpeg"));
    });
    let at = win::cursor();
    let start = Instant::now();
    for _ in 0..200 {
        win::move_absolute(at)?;
    }
    let input = start.elapsed() / 200;
    let ms = |d: Duration| format!("{:.2} ms", d.as_secs_f64() * 1000.0);
    Ok(format!(
        "screen            {}x{}\nCPU kernels       {} (C++)\ncapture full      {}\ncapture 320x200   {}\nresize -> 480w    {}\nchange detection  {}\nJPEG q85 full     {}\ninput round trip  {}\nGPU device        {}\nresize 1600x900 -> 1024x576: CPU {} | GPU {}{}\nGPU used for large resizes: {}{}",
        screen.w, screen.h, image::simd_name(), ms(capture), ms(patch), ms(small), ms(diff), ms(jpeg), ms(input), v.name, ms(v.cpu),
        v.gpu.map_or("-".into(), ms), if v.gpu.is_some() { if v.identical { " (identical output)" } else { " (OUTPUT DIFFERS, rejected)" } } else { "" },
        if v.used { "yes" } else { "no (CPU is faster or GPU unavailable)" },
        capture_report()
    ))
}
