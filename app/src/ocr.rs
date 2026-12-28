//! Windows 10/11 自带的本地 OCR（Windows.Media.Ocr）：不联网、不花 Token。
//! 系统没有装 OCR 语言包、或任何一步失败时返回 `None`，调用方走原有流程。
use crate::win::{self, Frame};
use nimbus_core::geom::Rect;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};

/// 识别屏幕区域内的文字，返回按行分组的 (词, 屏幕矩形)。
pub fn read(region: Rect) -> Option<Vec<Vec<(String, Rect)>>> {
    let raw = win::capture(region).ok()?;
    // 小字放大两倍识别率明显更高
    let scale = 2;
    let (w, h) = (region.w * scale, region.h * scale);
    let pixels = nimbus_core::image::resize(&raw.bgra, raw.w as usize, raw.h as usize, w as usize, h as usize);
    let frame = Frame { w, h, bgra: pixels.into() };
    // 单独线程：不受调用线程已有的 COM 单元类型影响
    std::thread::spawn(move || recognize(&frame).ok()).join().ok().flatten().map(|lines| {
        lines
            .into_iter()
            .map(|l| l.into_iter().map(|(t, r)| (t, Rect::new(region.x + r.x / scale, region.y + r.y / scale, r.w / scale, r.h / scale))).collect())
            .collect()
    })
}

fn recognize(f: &Frame) -> windows::core::Result<Vec<Vec<(String, Rect)>>> {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()?;
    let writer = DataWriter::new()?;
    writer.WriteBytes(&f.bgra)?;
    let buffer = writer.DetachBuffer()?;
    let bitmap = SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, f.w, f.h)?;
    let result = engine.RecognizeAsync(&bitmap)?.join()?;
    let mut out = Vec::new();
    for line in result.Lines()? {
        let mut words = Vec::new();
        for word in line.Words()? {
            let r = word.BoundingRect()?;
            words.push((word.Text()?.to_string(), Rect::new(r.X as i32, r.Y as i32, r.Width as i32, r.Height as i32)));
        }
        out.push(words);
    }
    Ok(out)
}
