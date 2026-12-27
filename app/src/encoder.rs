//! 屏幕 → H.264 Annex B（OpenH264，屏幕内容模式，无 B 帧）。不依赖 Windows，可在任何系统上测试。
use nimbus_core::yuv::{bgra_to_i420, fit};
use openh264::OpenH264API;
use openh264::encoder::{BitRate, Encoder, EncoderConfig, FrameRate, FrameType, UsageType};
use openh264::formats::YUVBuffer;

pub struct VideoEncoder {
    inner: Encoder,
    long_side: usize,
    size: (usize, usize),
}

impl VideoEncoder {
    pub fn new(long_side: u32, fps: u32) -> Result<Self, String> {
        let config = EncoderConfig::new()
            .usage_type(UsageType::ScreenContentRealTime)
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .bitrate(BitRate::from_bps(1_200_000));
        let inner = Encoder::with_api_config(OpenH264API::from_source(), config).map_err(|e| format!("H.264 encoder: {e}"))?;
        Ok(VideoEncoder { inner, long_side: long_side as usize, size: (0, 0) })
    }

    /// 返回 (编码数据, 是否关键帧)；编码器选择跳帧时返回 None。
    pub fn encode(&mut self, bgra: &[u8], w: i32, h: i32, force_key: bool) -> Result<Option<(Vec<u8>, bool)>, String> {
        let (w, h) = (w.max(0) as usize, h.max(0) as usize);
        if w < 16 || h < 16 || bgra.len() < w * h * 4 {
            return Err("Frame too small to encode".into());
        }
        let size = fit(w, h, self.long_side);
        let yuv = YUVBuffer::from_vec(bgra_to_i420(bgra, w, h, size.0, size.1), size.0, size.1);
        // 尺寸变化时编码器会自行重建并输出关键帧
        if force_key && size == self.size {
            self.inner.force_intra_frame();
        }
        self.size = size;
        let stream = self.inner.encode(&yuv).map_err(|e| format!("H.264 encode: {e}"))?;
        let key = matches!(stream.frame_type(), FrameType::IDR | FrameType::I);
        let data = stream.to_vec();
        Ok((!data.is_empty()).then_some((data, key)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nal_types(data: &[u8]) -> Vec<u8> {
        data.windows(4).filter(|w| w[..3] == [0, 0, 1]).map(|w| w[3] & 0x1f).collect()
    }

    #[test]
    fn produces_annex_b_with_parameter_sets_on_key_frames() {
        let mut encoder = VideoEncoder::new(960, 10).unwrap();
        let mut frame = vec![40u8; 1280 * 800 * 4];
        let (first, key) = encoder.encode(&frame, 1280, 800, true).unwrap().unwrap();
        assert!(key && first.starts_with(&[0, 0, 0, 1]));
        let types = nal_types(&first);
        assert!(types.contains(&7) && types.contains(&8) && types.contains(&5), "SPS, PPS, IDR: {types:?}");
        frame[..200_000].fill(220);
        let next = encoder.encode(&frame, 1280, 800, false).unwrap();
        assert!(next.is_none_or(|(_, key)| !key));
        let (forced, key) = encoder.encode(&frame, 1280, 800, true).unwrap().unwrap();
        assert!(key && nal_types(&forced).contains(&7));
    }
}
