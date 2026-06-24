use std::collections::VecDeque;
use std::time::{Duration, Instant};
use std::sync::Arc;
use parking_lot::Mutex;

const RTT_WINDOW_SIZE: usize = 30;
const LOSS_WINDOW_SIZE: usize = 100;

#[derive(Clone, Debug)]
pub struct NetworkStats {
    pub rtt_us: u32,
    pub jitter_us: u32,
    pub packet_loss_pct: f32,
    pub bandwidth_kbps: u32,
    pub frames_sent: u64,
    pub frames_lost: u64,
    pub bytes_sent: u64,
}

#[derive(Clone, Debug)]
pub struct QualitySettings {
    pub quality: u8,
    pub fps_cap: u8,
    pub bitrate_kbps: u32,
    pub codec: u8,
}

impl Default for QualitySettings {
    fn default() -> Self {
        Self {
            quality: 80,
            fps_cap: 60,
            bitrate_kbps: 20000,
            codec: 1,
        }
    }
}

pub struct CongestionController {
    rtt_history: VecDeque<u32>,
    frame_ack_times: VecDeque<(u32, Instant)>,
    frame_send_times: VecDeque<(u32, Instant)>,
    lost_frames: VecDeque<bool>,
    bytes_window: VecDeque<(Instant, u64)>,
    current_quality: QualitySettings,
    stats: NetworkStats,
    last_adjust: Instant,
    adjust_interval: Duration,
}

impl CongestionController {
    pub fn new() -> Self {
        Self {
            rtt_history: VecDeque::with_capacity(RTT_WINDOW_SIZE),
            frame_ack_times: VecDeque::with_capacity(1000),
            frame_send_times: VecDeque::with_capacity(1000),
            lost_frames: VecDeque::with_capacity(LOSS_WINDOW_SIZE),
            bytes_window: VecDeque::with_capacity(1000),
            current_quality: QualitySettings::default(),
            stats: NetworkStats {
                rtt_us: 0,
                jitter_us: 0,
                packet_loss_pct: 0.0,
                bandwidth_kbps: 0,
                frames_sent: 0,
                frames_lost: 0,
                bytes_sent: 0,
            },
            last_adjust: Instant::now(),
            adjust_interval: Duration::from_secs(2),
        }
    }

    pub fn on_frame_sent(&mut self, frame_id: u32, size: u64) {
        self.frame_send_times.push_back((frame_id, Instant::now()));
        self.bytes_window.push_back((Instant::now(), size));
        self.stats.frames_sent += 1;
        self.stats.bytes_sent += size;

        if self.frame_send_times.len() > 1000 {
            self.frame_send_times.pop_front();
        }
        self.cleanup_old_data();
    }

    pub fn on_frame_ack(&mut self, frame_id: u32) {
        let now = Instant::now();
        self.frame_ack_times.push_back((frame_id, now));

        if let Some((_, send_time)) = self.frame_send_times.iter().find(|(id, _)| *id == frame_id) {
            let rtt = now.duration_since(*send_time).as_micros() as u32;
            self.rtt_history.push_back(rtt);
            if self.rtt_history.len() > RTT_WINDOW_SIZE {
                self.rtt_history.pop_front();
            }
            self.lost_frames.push_back(false);
        }

        if self.frame_ack_times.len() > 1000 {
            self.frame_ack_times.pop_front();
        }
    }

    pub fn on_frame_lost(&mut self, _frame_id: u32) {
        self.stats.frames_lost += 1;
        self.lost_frames.push_back(true);
        if self.lost_frames.len() > LOSS_WINDOW_SIZE {
            self.lost_frames.pop_front();
        }
    }

    pub fn on_congestion_report(&mut self, rtt_us: u32, lost_frames: u32, bandwidth_kbps: u32) {
        self.stats.rtt_us = rtt_us;
        self.stats.bandwidth_kbps = bandwidth_kbps;

        self.rtt_history.push_back(rtt_us);
        if self.rtt_history.len() > RTT_WINDOW_SIZE {
            self.rtt_history.pop_front();
        }
    }

    pub fn get_stats(&self) -> NetworkStats {
        let mut stats = self.stats.clone();

        if !self.rtt_history.is_empty() {
            stats.rtt_us = self.rtt_history.iter().sum::<u32>() / self.rtt_history.len() as u32;

            let mean = stats.rtt_us as f32;
            let variance: f32 = self.rtt_history.iter()
                .map(|&rtt| (rtt as f32 - mean).powi(2))
                .sum::<f32>() / self.rtt_history.len() as f32;
            stats.jitter_us = variance.sqrt() as u32;
        }

        if !self.lost_frames.is_empty() {
            let lost = self.lost_frames.iter().filter(|&&l| l).count();
            stats.packet_loss_pct = (lost as f32 / self.lost_frames.len() as f32) * 100.0;
        }

        let now = Instant::now();
        let window = Duration::from_secs(5);
        let recent_bytes: u64 = self.bytes_window.iter()
            .filter(|(t, _)| now.duration_since(*t) < window)
            .map(|(_, b)| *b)
            .sum();
        let recent_secs = window.as_secs_f64();
        if recent_secs > 0.0 {
            stats.bandwidth_kbps = ((recent_bytes as f64 * 8.0) / recent_secs / 1000.0) as u32;
        }

        stats
    }

    pub fn should_adjust(&mut self) -> Option<QualitySettings> {
        if self.last_adjust.elapsed() < self.adjust_interval {
            return None;
        }

        let stats = self.get_stats();
        let mut new_quality = self.current_quality.clone();
        let mut changed = false;

        if stats.rtt_us > 100_000 || stats.packet_loss_pct > 10.0 {
            new_quality.quality = (new_quality.quality.saturating_sub(10)).max(20);
            new_quality.fps_cap = 30;
            new_quality.bitrate_kbps = (new_quality.bitrate_kbps * 70 / 100).max(1000);
            changed = true;
        } else if stats.rtt_us > 50_000 || stats.packet_loss_pct > 5.0 {
            new_quality.quality = (new_quality.quality.saturating_sub(5)).max(40);
            new_quality.fps_cap = 45;
            new_quality.bitrate_kbps = (new_quality.bitrate_kbps * 85 / 100).max(2000);
            changed = true;
        } else if stats.rtt_us < 20_000 && stats.packet_loss_pct < 1.0 {
            new_quality.quality = (new_quality.quality + 5).min(100);
            new_quality.fps_cap = 60;
            new_quality.bitrate_kbps = (new_quality.bitrate_kbps * 110 / 100).min(50000);
            changed = true;
        }

        if changed {
            self.current_quality = new_quality.clone();
            self.last_adjust = Instant::now();
            Some(new_quality)
        } else {
            None
        }
    }

    pub fn get_quality(&self) -> &QualitySettings {
        &self.current_quality
    }

    pub fn set_quality(&mut self, quality: QualitySettings) {
        self.current_quality = quality;
    }

    fn cleanup_old_data(&mut self) {
        let cutoff = Instant::now() - Duration::from_secs(30);
        while self.bytes_window.front().map_or(false, |(t, _)| *t < cutoff) {
            self.bytes_window.pop_front();
        }
    }
}

impl Clone for CongestionController {
    fn clone(&self) -> Self {
        Self {
            rtt_history: self.rtt_history.clone(),
            frame_ack_times: self.frame_ack_times.clone(),
            frame_send_times: self.frame_send_times.clone(),
            lost_frames: self.lost_frames.clone(),
            bytes_window: self.bytes_window.clone(),
            current_quality: self.current_quality.clone(),
            stats: self.stats.clone(),
            last_adjust: self.last_adjust,
            adjust_interval: self.adjust_interval,
        }
    }
}
