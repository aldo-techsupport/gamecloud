use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const AUDIO_CHANNELS: u16 = 2;
const AUDIO_SAMPLE_RATE: u32 = 48000;
const OPUS_FRAME_SIZE: usize = 960;
const JITTER_BUFFER_MIN_SAMPLES: usize = 960;
const JITTER_BUFFER_MAX_SAMPLES: usize = 48000;

pub struct AudioCapture {
    buffer: Arc<Mutex<Vec<f32>>>,
    _stream: cpal::Stream,
    sample_rate: u32,
    channels: u16,
}

impl AudioCapture {
    pub fn new() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_input_device()
            .ok_or("No audio input device found")?;

        let config = cpal::StreamConfig {
            channels: AUDIO_CHANNELS,
            sample_rate: cpal::SampleRate(AUDIO_SAMPLE_RATE),
            buffer_size: cpal::BufferSize::Default,
        };

        let buffer = Arc::new(Mutex::new(Vec::new()));
        let buffer_clone = buffer.clone();

        let stream = device.build_input_stream(
            &config,
            move |data: &[f32], _: &cpal::InputCallbackInfo| {
                if let Ok(mut buf) = buffer_clone.lock() {
                    buf.extend_from_slice(data);
                    let max_samples = (AUDIO_SAMPLE_RATE as usize * AUDIO_CHANNELS as usize) / 5;
                    if buf.len() > max_samples {
                        let drain = buf.len() - max_samples;
                        buf.drain(..drain);
                    }
                }
            },
            |err| eprintln!("[AUDIO] Capture error: {}", err),
            None,
        ).map_err(|e| format!("Failed to build input stream: {}", e))?;

        stream.play().map_err(|e| format!("Failed to start capture: {}", e))?;

        Ok(Self { buffer, _stream: stream, sample_rate: AUDIO_SAMPLE_RATE, channels: AUDIO_CHANNELS })
    }

    pub fn drain_samples(&self) -> Vec<f32> {
        let mut buf = match self.buffer.lock() {
            Ok(b) => b,
            Err(_) => return Vec::new(),
        };
        let samples = buf.clone();
        buf.clear();
        samples
    }

    pub fn drain_pcm16(&self) -> Vec<u8> {
        let samples = self.drain_samples();
        let mut bytes = Vec::with_capacity(samples.len() * 2);
        for &s in &samples {
            let s16 = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
            bytes.extend_from_slice(&s16.to_le_bytes());
        }
        bytes
    }

    pub fn drain_opus_like(&self) -> Vec<u8> {
        let samples = self.drain_samples();
        if samples.is_empty() { return Vec::new(); }

        let mut output = Vec::new();
        let pcm16: Vec<i16> = samples.iter()
            .map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)
            .collect();

        let frame_samples = OPUS_FRAME_SIZE * AUDIO_CHANNELS as usize;
        for chunk in pcm16.chunks(frame_samples) {
            if chunk.len() < frame_samples {
                break;
            }
            let mut frame = Vec::with_capacity(chunk.len() * 2);
            for &s in chunk {
                frame.extend_from_slice(&s.to_le_bytes());
            }
            output.extend_from_slice(&(frame.len() as u16).to_le_bytes());
            output.extend_from_slice(&frame);
        }

        output
    }

    pub fn sample_rate(&self) -> u32 { self.sample_rate }
    pub fn channels(&self) -> u16 { self.channels }
}

pub struct AudioManager {
    ring: Arc<Mutex<VecDeque<f32>>>,
    _stream: cpal::Stream,
    sample_rate: u32,
    channels: u16,
    underrun_count: Arc<Mutex<u64>>,
}

impl AudioManager {
    pub fn new_playback(sample_rate: u32, channels: u16) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host.default_output_device()
            .ok_or("No audio output device")?;

        let mut actual_channels = channels;
        let mut actual_rate = sample_rate;

        let supported = device.supported_output_configs()
            .map_err(|e| format!("Query configs: {}", e))?
            .find(|c| c.channels() == channels && c.min_sample_rate().0 <= sample_rate && c.max_sample_rate().0 >= sample_rate);

        let config = match supported {
            Some(cfg) => {
                cpal::StreamConfig {
                    channels: cfg.channels(),
                    sample_rate: cpal::SampleRate(sample_rate),
                    buffer_size: cpal::BufferSize::Default,
                }
            }
            None => {
                let fallback = device.supported_output_configs()
                    .map_err(|e| format!("Query configs: {}", e))?
                    .next()
                    .ok_or("No output config available")?;
                actual_channels = fallback.channels();
                actual_rate = fallback.min_sample_rate().0.max(sample_rate).min(fallback.max_sample_rate().0);
                eprintln!("[AUDIO] Using fallback config: {}ch {}Hz (requested {}ch {}Hz)",
                    actual_channels, actual_rate, channels, sample_rate);
                cpal::StreamConfig {
                    channels: fallback.channels(),
                    sample_rate: cpal::SampleRate(actual_rate),
                    buffer_size: cpal::BufferSize::Default,
                }
            }
        };

        let ring = Arc::new(Mutex::new(VecDeque::<f32>::with_capacity(actual_rate as usize * actual_channels as usize)));
        let ring_clone = ring.clone();
        let underrun_count = Arc::new(Mutex::new(0u64));
        let underrun_clone = underrun_count.clone();
        let stream_channels = actual_channels;

        let stream = device.build_output_stream(
            &config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                if let Ok(mut buf) = ring_clone.lock() {
                    let available = buf.len();
                    let needed = data.len();
                    let min_fill = JITTER_BUFFER_MIN_SAMPLES * stream_channels as usize;

                    if available >= needed {
                        for sample in data.iter_mut() {
                            *sample = buf.pop_front().unwrap_or(0.0);
                        }
                    } else if available >= min_fill {
                        for sample in data.iter_mut() {
                            *sample = buf.pop_front().unwrap_or(0.0);
                        }
                    } else if available > 0 {
                        for sample in data.iter_mut() {
                            *sample = buf.pop_front().unwrap_or(0.0);
                        }
                    } else {
                        if let Ok(mut c) = underrun_clone.lock() {
                            *c += 1;
                        }
                        for sample in data.iter_mut() {
                            *sample = 0.0;
                        }
                    }
                }
            },
            |err| eprintln!("[AUDIO] Playback error: {}", err),
            None,
        ).map_err(|e| format!("Build output stream failed: {}", e))?;

        stream.play().map_err(|e| format!("Start playback failed: {}", e))?;
        Ok(Self { ring, _stream: stream, sample_rate: actual_rate, channels: actual_channels, underrun_count })
    }

    pub fn feed_samples(&self, samples: &[f32]) {
        if let Ok(mut buf) = self.ring.lock() {
            buf.extend(samples.iter().copied());
            if buf.len() > JITTER_BUFFER_MAX_SAMPLES {
                let drain = buf.len() - JITTER_BUFFER_MAX_SAMPLES;
                buf.drain(..drain);
            }
        }
    }

    pub fn feed_pcm16_bytes(&self, bytes: &[u8]) {
        let samples = bytes_to_samples(bytes);
        self.feed_samples(&samples);
    }

    pub fn feed_encoded(&self, data: &[u8]) {
        let mut offset = 0;
        while offset + 2 <= data.len() {
            let frame_len = u16::from_le_bytes([data[offset], data[offset + 1]]) as usize;
            offset += 2;
            if offset + frame_len > data.len() { break; }
            if frame_len == 0 { continue; }

            let frame_bytes = &data[offset..offset + frame_len];
            let samples = bytes_to_samples(frame_bytes);
            self.feed_samples(&samples);
            offset += frame_len;
        }
    }

    pub fn underrun_count(&self) -> u64 {
        self.underrun_count.lock().map(|c| *c).unwrap_or(0)
    }

    pub fn buffer_level(&self) -> usize {
        self.ring.lock().map(|b| b.len()).unwrap_or(0)
    }

    pub fn sample_rate(&self) -> u32 { self.sample_rate }
    pub fn channels(&self) -> u16 { self.channels }
}

pub fn samples_to_bytes(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        let s16 = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        bytes.extend_from_slice(&s16.to_le_bytes());
    }
    bytes
}

pub fn bytes_to_samples(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(2)
        .map(|c| {
            let s16 = i16::from_le_bytes([c[0], c[1]]);
            s16 as f32 / 32767.0
        })
        .collect()
}
