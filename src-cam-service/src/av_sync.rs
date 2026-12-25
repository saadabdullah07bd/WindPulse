use std::time::Instant;

use crate::protocol::PhoneMicConfig;

/// Coordinates real-time Audio-Video synchronization between the H.264 camera pipeline
/// and the raw PCM phone microphone stream so voice never arrives ahead of video frames.
pub struct AvSyncState {
    epoch: Instant,
    pub video_streaming: bool,
    pub video_fps: u32,
    pub consumer_active: bool,
    pub host_proc_ewma_ms: f32,
    last_video_pts_us: u64,
    last_video_arrival_us: u64,
    last_audio_pts_us: u64,
    last_audio_arrival_us: u64,
    android_transit_delta_ewma_ms: Option<f32>,
    pts_domain_locked: bool,
}

impl AvSyncState {
    pub fn new() -> Self {
        Self {
            epoch: Instant::now(),
            video_streaming: false,
            video_fps: 30,
            consumer_active: false,
            host_proc_ewma_ms: 6.0,
            last_video_pts_us: 0,
            last_video_arrival_us: 0,
            last_audio_pts_us: 0,
            last_audio_arrival_us: 0,
            android_transit_delta_ewma_ms: None,
            pts_domain_locked: false,
        }
    }

    fn now_us(&self) -> u64 {
        self.epoch.elapsed().as_micros() as u64
    }

    pub fn set_video_streaming(&mut self, streaming: bool, fps: u32) {
        self.video_streaming = streaming;
        if fps > 0 {
            self.video_fps = fps;
        }
        if !streaming {
            self.last_video_pts_us = 0;
            self.last_video_arrival_us = 0;
            self.android_transit_delta_ewma_ms = None;
            self.pts_domain_locked = false;
        }
    }

    pub fn set_consumer_active(&mut self, active: bool) {
        self.consumer_active = active;
    }

    /// Called right after a decoded (and optionally AI/GPU processed) video frame lands in SHM.
    pub fn record_video_frame(&mut self, pts_us: u64, host_proc_ms: f32, fps: u32) {
        self.video_streaming = true;
        if fps > 0 {
            self.video_fps = fps;
        }
        let clamped = host_proc_ms.clamp(0.5, 250.0);
        // Fast attack when AI blur turns on, gentle decay so sync doesn't jitter frame-to-frame.
        let alpha = if clamped > self.host_proc_ewma_ms { 0.35 } else { 0.08 };
        self.host_proc_ewma_ms = self.host_proc_ewma_ms * (1.0 - alpha) + clamped * alpha;

        self.last_video_pts_us = pts_us;
        self.last_video_arrival_us = self.now_us();
        self.recompute_pts_delta();
    }

    /// Called when an audio packet arrives from Android (`audio_codec=raw`).
    pub fn record_audio_packet(&mut self, pts_us: u64) {
        self.last_audio_pts_us = pts_us;
        self.last_audio_arrival_us = self.now_us();
        self.recompute_pts_delta();
    }

    fn recompute_pts_delta(&mut self) {
        if !self.video_streaming
            || self.last_video_pts_us <= 1_000_000
            || self.last_audio_pts_us <= 1_000_000
            || self.last_video_arrival_us == 0
            || self.last_audio_arrival_us == 0
        {
            return;
        }

        // Only pair samples whose host arrival times are close (< 2 seconds apart).
        let arr_diff = (self.last_video_arrival_us as i64) - (self.last_audio_arrival_us as i64);
        if arr_diff.abs() > 2_000_000 {
            return;
        }

        // delta_us = (T_v - pts_v) - (T_a - pts_a) = (T_v - T_a) - (pts_v - pts_a)
        // If both Camera2/MediaCodec and AudioRecord share Android monotonic clock, clock offset cancels
        // cleanly and delta_us equals exact (Android video encode+net latency - audio capture+net latency).
        let pts_diff = (self.last_video_pts_us as i64) - (self.last_audio_pts_us as i64);
        let delta_ms = (arr_diff - pts_diff) as f32 / 1000.0;

        // Sanity guard: reject mismatched clock domains (e.g., 0-based MediaCodec PTS vs uptime AudioRecord PTS).
        if (-25.0..=450.0).contains(&delta_ms) {
            let clamped = delta_ms.max(0.0);
            self.pts_domain_locked = true;
            self.android_transit_delta_ewma_ms = Some(match self.android_transit_delta_ewma_ms {
                Some(prev) => {
                    let a = if clamped > prev { 0.25 } else { 0.06 };
                    prev * (1.0 - a) + clamped * a
                }
                None => clamped,
            });
        } else {
            self.pts_domain_locked = false;
            self.android_transit_delta_ewma_ms = None;
        }
    }

    /// Computes `(measured_video_lead_ms, target_delay_line_hold_ms, pts_sync_locked)`.
    pub fn compute_target_hold_ms(
        &self,
        cfg: &PhoneMicConfig,
        wasapi_queued_ms: f32,
    ) -> (f32, u32, bool) {
        if !self.video_streaming {
            let manual_only = (cfg.sync_offset_ms as f32).clamp(0.0, 800.0).round() as u32;
            return (0.0, manual_only, false);
        }

        // Physical Camera2 + H.264 encode baseline lead over raw PCM capture when PTS domains differ
        let fallback_transit_ms = if self.video_fps >= 50 { 45.0 } else { 62.0 };
        let transit_lead_ms = self
            .android_transit_delta_ewma_ms
            .unwrap_or(fallback_transit_ms);

        // Windows FrameServer + MediaStream worker cadence (~0.75 frame interval when active)
        let pacing_factor = if self.consumer_active { 0.85 } else { 0.65 };
        let vcam_pacing_ms = ((1000.0 / (self.video_fps.max(1) as f32)) * pacing_factor).clamp(8.0, 55.0);

        let total_video_lead_ms = transit_lead_ms + self.host_proc_ewma_ms + vcam_pacing_ms;

        if !cfg.auto_sync {
            let manual_only = (cfg.sync_offset_ms as f32).clamp(0.0, 800.0).round() as u32;
            return (total_video_lead_ms, manual_only, self.pts_domain_locked);
        }

        // Subtract audio's own measured latency: 10ms RNNoise frame + live WASAPI buffer padding
        let audio_own_ms = 10.0 + wasapi_queued_ms.clamp(0.0, 120.0);
        let desired_hold_ms =
            (total_video_lead_ms - audio_own_ms + (cfg.sync_offset_ms as f32)).clamp(0.0, 800.0);

        (
            total_video_lead_ms,
            desired_hold_ms.round() as u32,
            self.pts_domain_locked,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_av_sync_computes_hold_and_handles_mismatched_pts_domain() {
        let mut sync = AvSyncState::new();
        let cfg = PhoneMicConfig::default();

        // Standalone mic (video stopped) -> 0ms auto hold
        let (v_off, h_off, locked_off) = sync.compute_target_hold_ms(&cfg, 18.0);
        assert_eq!(v_off, 0.0);
        assert_eq!(h_off, 0);
        assert!(!locked_off);

        // Video starts with 22ms GPU/AI decode cost at 30fps, 0-based PTS (different clock domain from audio)
        sync.record_video_frame(33_000, 22.0, 30);
        sync.record_audio_packet(90_000_000);
        let (v_lead, hold, locked) = sync.compute_target_hold_ms(&cfg, 18.0);
        assert!(!locked, "0-based PTS vs uptime PTS must fall back safely");
        assert!(v_lead > 80.0 && v_lead < 140.0, "lead={v_lead}");
        assert!(hold >= 40 && hold <= 120, "hold={hold}");

        // Matching monotonic PTS domain: video arrives 60ms later for the same capture PTS
        let mut sync2 = AvSyncState::new();
        sync2.last_video_pts_us = 100_000_000;
        sync2.last_video_arrival_us = 500_000;
        sync2.last_audio_pts_us = 100_050_000; // audio captured 50ms later
        sync2.last_audio_arrival_us = 480_000; // yet audio arrived 20ms earlier -> video 70ms slower
        sync2.video_streaming = true;
        sync2.video_fps = 30;
        sync2.host_proc_ewma_ms = 20.0;
        sync2.recompute_pts_delta();

        assert!(sync2.pts_domain_locked);
        let (_, hold2, locked2) = sync2.compute_target_hold_ms(&cfg, 15.0);
        assert!(locked2);
        // 70ms transit + 20ms decode + ~19.5ms pacing - (10ms + 15ms audio) ≈ 85ms
        assert!(hold2 >= 70 && hold2 <= 100, "hold2={hold2}");
    }
}
