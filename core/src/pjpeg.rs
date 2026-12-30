//! 多核 JPEG：按 MCU 行切条带并行编码，再用 JPEG 标准的重启标记（DRI / RSTn）拼成一张图。
//! DCT 与量化逐块独立，解码出的像素与单线程编码逐字节相同；结构对不上就返回 None，调用方走单线程。

/// 小图开线程不划算
const MIN_PIXELS: usize = 400_000;

pub fn threads() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get().min(8)))
}

/// `encode(起始行, 行数)` 把原图的这一条编码成独立的基线 JPEG（标准哈夫曼表、无重启间隔）。
/// `full_chroma`：4:4:4（MCU 8×8），否则 4:2:0（16×16）。
pub fn encode<F>(width: usize, height: usize, full_chroma: bool, threads: usize, encode: F) -> Option<Vec<u8>>
where
    F: Fn(usize, usize) -> Option<Vec<u8>> + Sync,
{
    let mcu = if full_chroma { 8 } else { 16 };
    if threads < 2 || width == 0 || height > 0xFFFF || width * height < MIN_PIXELS {
        return None;
    }
    let (per_row, rows) = (width.div_ceil(mcu), height.div_ceil(mcu));
    // 重启间隔是 16 位：条带太大就多切几条
    let strip = rows.div_ceil(threads).min(0xFFFF / per_row);
    if strip == 0 || strip >= rows {
        return None;
    }
    let count = rows.div_ceil(strip);
    let parts: Vec<Option<Vec<u8>>> = std::thread::scope(|s| {
        // 条带数可能超过线程数（超大图）：分批
        let encode = &encode;
        let mut out = Vec::with_capacity(count);
        for batch in (0..count).step_by(threads) {
            let handles: Vec<_> = (batch..count.min(batch + threads))
                .map(|i| s.spawn(move || encode(i * strip * mcu, (height - i * strip * mcu).min(strip * mcu))))
                .collect();
            out.extend(handles.into_iter().map(|h| h.join().ok().flatten()));
        }
        out
    });
    stitch(&parts.into_iter().collect::<Option<Vec<_>>>()?, height as u16, (strip * per_row) as u16)
}

/// 条带高度（MCU 行数）：切得细，改动一处只需重编一小条
const BAND: usize = 8;

/// 上一张图的像素与各条带编码结果。画面大部分没变时（点一个按钮、敲几个字）只重编变化的条带。
#[derive(Default)]
pub struct Cache {
    key: (usize, usize, u8),
    pixels: std::sync::Arc<Vec<u8>>,
    parts: Vec<Vec<u8>>,
    /// 最近一次复用的条带数
    pub reused: usize,
}

#[allow(clippy::too_many_arguments)]
/// 与 `encode` 相同，但像素逐字节没变的条带直接沿用上次结果。输出与不用缓存时逐字节一致。
pub fn encode_cached<F>(cache: &mut Cache, bgra: &std::sync::Arc<Vec<u8>>, width: usize, height: usize, quality: u8, full_chroma: bool, threads: usize, encode: F) -> Option<Vec<u8>>
where
    F: Fn(usize, usize) -> Option<Vec<u8>> + Sync,
{
    let mcu = if full_chroma { 8 } else { 16 };
    if threads < 2 || width == 0 || height > 0xFFFF || width * height < MIN_PIXELS || bgra.len() < width * height * 4 {
        return None;
    }
    let (per_row, rows) = (width.div_ceil(mcu), height.div_ceil(mcu));
    let strip = BAND.min(0xFFFF / per_row);
    if strip == 0 || strip >= rows {
        return None;
    }
    let (count, lines) = (rows.div_ceil(strip), strip * mcu);
    let usable = cache.key == (width, height, quality) && cache.parts.len() == count;
    let range = |i: usize| i * lines * width * 4..(height.min((i + 1) * lines)) * width * 4;
    let todo: Vec<usize> = (0..count).filter(|&i| !usable || cache.pixels[range(i)] != bgra[range(i)]).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done: Vec<(usize, Option<Vec<u8>>)> = std::thread::scope(|s| {
        let (encode, todo, next) = (&encode, &todo, &next);
        let workers: Vec<_> = (0..threads.min(todo.len()))
            .map(|_| {
                s.spawn(move || {
                    let mut out = Vec::new();
                    while let Some(&i) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        out.push((i, encode(i * lines, (height - i * lines).min(lines))));
                    }
                    out
                })
            })
            .collect();
        workers.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let mut parts = if usable { std::mem::take(&mut cache.parts) } else { vec![Vec::new(); count] };
    *cache = Cache::default();
    if done.len() != todo.len() {
        return None;
    }
    for (i, part) in done {
        parts[i] = part?;
    }
    let out = stitch(&parts, height as u16, (strip * per_row) as u16)?;
    *cache = Cache { key: (width, height, quality), pixels: bgra.clone(), parts, reused: count - todo.len() };
    Some(out)
}

struct Parsed<'a> {
    /// SOI 到 SOS 之前的各段
    head: &'a [u8],
    /// SOS 段本身
    scan: &'a [u8],
    data: &'a [u8],
    /// SOF0 中高度字段在 head 里的偏移
    height_at: usize,
}

fn parse(jpeg: &[u8]) -> Option<Parsed<'_>> {
    if jpeg.len() < 4 || jpeg[..2] != [0xFF, 0xD8] || jpeg[jpeg.len() - 2..] != [0xFF, 0xD9] {
        return None;
    }
    let (mut at, mut height_at) = (2, None);
    loop {
        let header = jpeg.get(at..at + 4)?;
        let (marker, end) = (header[1], at + 2 + usize::from(u16::from_be_bytes([header[2], header[3]])));
        if header[0] != 0xFF || end > jpeg.len() - 2 {
            return None;
        }
        match marker {
            0xC0 => height_at = Some(at + 5),
            // 渐进式等其他帧类型、自带的重启间隔：不拼
            0xC1..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF | 0xDD => return None,
            0xDA => {
                // 必须是三个分量交织在一个扫描里
                if jpeg.get(at + 4) != Some(&3) {
                    return None;
                }
                return Some(Parsed { head: &jpeg[..at], scan: &jpeg[at..end], data: &jpeg[end..jpeg.len() - 2], height_at: height_at? });
            }
            _ => {}
        }
        at = end;
    }
}

fn stitch(parts: &[Vec<u8>], height: u16, interval: u16) -> Option<Vec<u8>> {
    let parsed: Vec<Parsed> = parts.iter().map(|p| parse(p)).collect::<Option<_>>()?;
    let first = parsed.first()?;
    // 除高度外的所有表头必须一致（量化表、哈夫曼表、宽度、抽样）
    let same = |p: &Parsed| {
        p.scan == first.scan
            && p.height_at == first.height_at
            && p.head.len() == first.head.len()
            && p.head[..p.height_at] == first.head[..first.height_at]
            && p.head[p.height_at + 2..] == first.head[first.height_at + 2..]
            // 出现扫描之外的标记说明还有第二个扫描
            && !p.data.windows(2).any(|w| w[0] == 0xFF && w[1] != 0x00 && w[1] != 0xFF)
    };
    if !parsed.iter().all(same) {
        return None;
    }
    let mut out = Vec::with_capacity(parts.iter().map(Vec::len).sum());
    out.extend_from_slice(first.head);
    out[first.height_at..first.height_at + 2].copy_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&[0xFF, 0xDD, 0x00, 0x04]);
    out.extend_from_slice(&interval.to_be_bytes());
    out.extend_from_slice(first.scan);
    for (i, p) in parsed.iter().enumerate() {
        if i > 0 {
            out.extend_from_slice(&[0xFF, 0xD0 + ((i - 1) % 8) as u8]);
        }
        out.extend_from_slice(p.data);
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(bgra: &[u8], w: usize, top: usize, rows: usize, quality: u8, full: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut e = jpeg_encoder::Encoder::new(&mut out, quality);
        e.set_sampling_factor(if full { jpeg_encoder::SamplingFactor::F_1_1 } else { jpeg_encoder::SamplingFactor::F_2_2 });
        e.encode(&bgra[top * w * 4..(top + rows) * w * 4], w as u16, rows as u16, jpeg_encoder::ColorType::Bgra).unwrap();
        out
    }

    fn pixels(jpeg: &[u8]) -> (u16, u16, Vec<u8>) {
        let mut d = jpeg_decoder::Decoder::new(jpeg);
        let data = d.decode().expect("stitched JPEG must decode");
        let i = d.info().unwrap();
        (i.width, i.height, data)
    }

    #[test]
    fn stitched_image_decodes_to_the_same_pixels_as_one_pass() {
        for (w, h) in [(1920, 1080), (1601, 901), (2560, 1600), (800, 503)] {
            let src: Vec<u8> = (0..w * h * 4).map(|i: usize| (i.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
            for (quality, full) in [(85, true), (60, false), (92, true)] {
                for threads in [2, 3, 8, 16] {
                    let whole = one(&src, w, 0, h, quality, full);
                    let split = encode(w, h, full, threads, |top, rows| Some(one(&src, w, top, rows, quality, full))).expect("parallel path");
                    assert!(pixels(&whole) == pixels(&split), "{w}x{h} q{quality} t{threads}");
                }
            }
        }
    }

    #[test]
    fn cached_output_is_byte_identical_to_a_fresh_encode() {
        let (w, h) = (1920usize, 1080usize);
        let mut src: Vec<u8> = (0..w * h * 4).map(|i: usize| (i.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
        let mut cache = Cache::default();
        for (step, (quality, full)) in [(85, true), (85, true), (85, true), (60, false), (60, false), (92, true)].into_iter().enumerate() {
            // 每一步改一小块（含最后一行），其余条带应沿用缓存
            let at = (step * 210).min(h - 1) * w * 4 + 400;
            src[at..at + 64].fill(step as u8 * 40);
            src[w * h * 4 - 8] = step as u8;
            let frame = std::sync::Arc::new(src.clone());
            let go = |c: &mut Cache| encode_cached(c, &frame, w, h, quality, full, 8, |top, rows| Some(one(&src, w, top, rows, quality, full))).expect("banded");
            let cached = go(&mut cache);
            assert!(cached == go(&mut Cache::default()), "step {step}");
            assert!(pixels(&cached) == pixels(&one(&src, w, 0, h, quality, full)), "step {step}");
            if step == 1 || step == 2 {
                assert!(cache.reused >= 10, "reused {}", cache.reused);
            }
        }
    }

    #[test]
    fn falls_back_when_it_cannot_stitch() {
        assert!(encode(100, 100, true, 8, |_, _| Some(vec![])).is_none(), "small images stay single-threaded");
        assert!(encode(1920, 1080, true, 1, |_, _| Some(vec![])).is_none());
        assert!(encode(1920, 1080, true, 4, |_, _| Some(vec![1, 2, 3, 4, 5])).is_none(), "garbage is rejected");
        assert!(encode(1920, 1080, true, 4, |_, _| None).is_none());
    }
}
