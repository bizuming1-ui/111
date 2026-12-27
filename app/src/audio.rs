//! 麦克风采集（16 kHz 单声道）与回复播放（48 kHz 单声道），使用系统自带的 winmm。
use std::collections::VecDeque;
use windows::Win32::Media::Audio::*;
use windows::core::PSTR;

const WAVE_MAPPER_ID: u32 = u32::MAX;
const HEADER: u32 = size_of::<WAVEHDR>() as u32;
/// 每块 40 ms。
const IN_SAMPLES: usize = 640;

fn format(rate: u32) -> WAVEFORMATEX {
    WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: rate, nAvgBytesPerSec: rate * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 }
}

struct Block {
    header: Box<WAVEHDR>,
    data: Box<[i16]>,
}

impl Block {
    fn new(mut data: Box<[i16]>) -> Self {
        let header = Box::new(WAVEHDR { lpData: PSTR(data.as_mut_ptr() as *mut u8), dwBufferLength: (data.len() * 2) as u32, ..Default::default() });
        Block { header, data }
    }
    fn done(&self) -> bool {
        // 驱动在别的线程改这个标志
        unsafe { std::ptr::read_unaligned(std::ptr::addr_of!(self.header.dwFlags)) & WHDR_DONE != 0 }
    }
}

/// 只在按住说话时打开；丢弃即关闭麦克风。
pub struct Mic {
    handle: HWAVEIN,
    blocks: Vec<Block>,
    next: usize,
}

impl Mic {
    pub fn open() -> Result<Self, String> {
        unsafe {
            let mut handle = HWAVEIN::default();
            let code = waveInOpen(Some(&mut handle), WAVE_MAPPER_ID, &format(16_000), None, None, CALLBACK_NULL);
            if code != 0 {
                return Err(format!("Microphone unavailable (winmm error {code}); check Windows privacy settings"));
            }
            let mut mic = Mic { handle, blocks: Vec::new(), next: 0 };
            for _ in 0..16 {
                let mut block = Block::new(vec![0i16; IN_SAMPLES].into_boxed_slice());
                if waveInPrepareHeader(handle, &mut *block.header, HEADER) != 0 || waveInAddBuffer(handle, &mut *block.header, HEADER) != 0 {
                    return Err("Microphone buffer setup failed".into());
                }
                mic.blocks.push(block);
            }
            if waveInStart(handle) != 0 {
                return Err("Microphone could not start".into());
            }
            Ok(mic)
        }
    }

    /// 取走已录好的样本（按录制顺序）。
    pub fn read(&mut self, out: &mut VecDeque<i16>) {
        for _ in 0..self.blocks.len() {
            let block = &mut self.blocks[self.next];
            if !block.done() {
                break;
            }
            let n = ({ block.header.dwBytesRecorded } as usize / 2).min(block.data.len());
            out.extend(&block.data[..n]);
            let flags = { block.header.dwFlags } & !WHDR_DONE;
            block.header.dwFlags = flags;
            unsafe {
                let _ = waveInAddBuffer(self.handle, &mut *block.header, HEADER);
            }
            self.next = (self.next + 1) % self.blocks.len();
        }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        unsafe {
            let _ = waveInReset(self.handle);
            for block in &mut self.blocks {
                let _ = waveInUnprepareHeader(self.handle, &mut *block.header, HEADER);
            }
            let _ = waveInClose(self.handle);
        }
    }
}

pub struct Speaker {
    handle: HWAVEOUT,
    queue: VecDeque<Block>,
}

impl Speaker {
    pub fn open() -> Option<Self> {
        let mut handle = HWAVEOUT::default();
        let code = unsafe { waveOutOpen(Some(&mut handle), WAVE_MAPPER_ID, &format(48_000), None, None, CALLBACK_NULL) };
        (code == 0).then(|| Speaker { handle, queue: VecDeque::new() })
    }

    fn reap(&mut self) {
        while self.queue.front().is_some_and(Block::done) {
            if let Some(mut block) = self.queue.pop_front() {
                unsafe {
                    let _ = waveOutUnprepareHeader(self.handle, &mut *block.header, HEADER);
                }
            }
        }
    }

    pub fn play(&mut self, pcm: &[u8]) {
        self.reap();
        // 积压超过上限时丢弃，避免内存无限增长
        if pcm.len() < 2 || self.queue.len() > 2000 {
            return;
        }
        let mut block = Block::new(pcm.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect());
        unsafe {
            if waveOutPrepareHeader(self.handle, &mut *block.header, HEADER) == 0 && waveOutWrite(self.handle, &mut *block.header, HEADER) == 0 {
                self.queue.push_back(block);
            }
        }
    }

    /// 用户打断：立即停掉未播完的声音。
    pub fn stop(&mut self) {
        unsafe {
            let _ = waveOutReset(self.handle);
        }
        self.reap();
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop();
        unsafe {
            let _ = waveOutClose(self.handle);
        }
    }
}
