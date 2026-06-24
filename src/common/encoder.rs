use openh264::encoder::{Encoder, EncoderConfig};
use openh264::formats::{BgraSliceU8, YUVBuffer, YUVSource};
use openh264::OpenH264API;

pub struct H264Encoder {
    encoder: Encoder,
    width: u32,
    height: u32,
    frame_count: u64,
    keyframe_interval: u64,
    last_keyframe: u64,
}

impl H264Encoder {
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let api = OpenH264API::from_source();
        let config = EncoderConfig::new()
            .max_frame_rate(60.0)
            .set_bitrate_bps(8_000_000);
        let encoder = Encoder::with_api_config(api, config)
            .map_err(|e| format!("H264 encoder init failed: {}", e))?;

        Ok(Self {
            encoder,
            width,
            height,
            frame_count: 0,
            keyframe_interval: 60,
            last_keyframe: 0,
        })
    }

    pub fn set_quality(&mut self, quality: u8) {
        self.keyframe_interval = match quality {
            0..=30 => 120,
            31..=60 => 60,
            61..=80 => 30,
            _ => 15,
        };
    }

    pub fn encode(&mut self, bgra_data: &[u8], width: u32, height: u32) -> Option<EncodedFrame> {
        let w = width as usize;
        let h = height as usize;

        if w % 2 != 0 || h % 2 != 0 {
            return None;
        }

        let bgra_source = BgraSliceU8::new(bgra_data, (w, h));
        let mut yuv_buf = YUVBuffer::new(w, h);
        yuv_buf.read_rgb(bgra_source);

        let is_keyframe = self.frame_count - self.last_keyframe >= self.keyframe_interval
            || self.frame_count == 0;

        match self.encoder.encode(&yuv_buf) {
            Ok(encoded) => {
                let bitstream = encoded.to_vec();

                if is_keyframe {
                    self.last_keyframe = self.frame_count;
                }
                self.frame_count += 1;

                Some(EncodedFrame {
                    data: bitstream,
                    width,
                    height,
                    is_keyframe,
                    frame_number: self.frame_count,
                    timestamp_us: std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_micros() as u64,
                })
            }
            Err(e) => {
                eprintln!("[H264] Encode error: {}", e);
                None
            }
        }
    }

    pub fn request_keyframe(&mut self) {
        self.encoder.force_intra_frame();
        self.last_keyframe = 0;
    }

    pub fn frame_count(&self) -> u64 { self.frame_count }
    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
}

pub struct EncodedFrame {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub is_keyframe: bool,
    pub frame_number: u64,
    pub timestamp_us: u64,
}

pub struct H264Decoder {
    decoder: openh264::decoder::Decoder,
    width: u32,
    height: u32,
    rgba_buffer: Vec<u8>,
}

impl H264Decoder {
    pub fn new() -> Result<Self, String> {
        let api = OpenH264API::from_source();
        let decoder = openh264::decoder::Decoder::with_api_config(
            api,
            openh264::decoder::DecoderConfig::new(),
        )
        .map_err(|e| format!("H264 decoder init failed: {}", e))?;

        Ok(Self {
            decoder,
            width: 0,
            height: 0,
            rgba_buffer: Vec::new(),
        })
    }

    pub fn decode(&mut self, h264_data: &[u8]) -> Option<DecodedFrame> {
        let output = match self.decoder.decode(h264_data) {
            Ok(Some(yuv)) => yuv,
            Ok(None) => return None,
            Err(e) => {
                eprintln!("[H264] Decode error: {}", e);
                return None;
            }
        };

        let (w, h) = output.dimensions();
        let w = w as u32;
        let h = h as u32;

        if self.width != w || self.height != h {
            self.width = w;
            self.height = h;
            self.rgba_buffer.resize((w * h * 4) as usize, 0);
        }

        output.write_rgba8(&mut self.rgba_buffer);

        Some(DecodedFrame {
            data: self.rgba_buffer.clone(),
            width: w,
            height: h,
        })
    }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }
}

pub struct DecodedFrame {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}
