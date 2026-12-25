// src-tauri/src/voice/barge_in.rs
// Real-time speech barge-in detector with honest latency instrumentation.
//
// NOTE:
// - This detector does NOT implement Acoustic Echo Cancellation (AEC).
// - `echo_gate_rms` is an RMS energy gate only, not true echo cancellation.
// - With default `speech_frames_threshold = 4` and 512-sample chunks at 16 kHz,
//   the minimum confirmation window is 128.0 ms (NOT < 15 ms).
// - Combined with Silero VAD (`min_speech_duration = 250 ms`), real end-to-end
//   barge-in latency must be confirmed by hardware measurements.

use super::player::AudioPlayer;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 16_000;
pub const DEFAULT_FRAME_SAMPLES: usize = 512;
pub const AEC_EVALUATION_STATUS: &str =
    "not_integrated: RMS energy gate + VAD gating only; true AEC (e.g. WebRTC AEC3 / speexdsp) is not linked in the current audio pipeline";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BargeInMetrics {
    pub enabled: bool,
    pub is_speaking: bool,
    pub barge_in_count: u64,
    pub sample_rate_hz: u32,
    pub last_frame_samples: usize,
    pub speech_frames_threshold: u64,
    /// Minimum theoretical speech confirmation window based on frame size and threshold.
    pub min_confirmation_window_ms: f64,
    /// Measured time from first speech chunk in the triggering burst to `player.stop()` completion.
    pub last_onset_to_trigger_ms: Option<f64>,
    pub min_onset_to_trigger_ms: Option<f64>,
    pub max_onset_to_trigger_ms: Option<f64>,
    /// Measured time spent inside `player.stop()` on the most recent barge-in trigger.
    pub last_stop_latency_ms: Option<f64>,
    pub min_stop_latency_ms: Option<f64>,
    pub max_stop_latency_ms: Option<f64>,
    pub avg_stop_latency_ms: Option<f64>,
    /// Count of high-RMS chunks rejected because VAD classified them as non-speech (e.g. speaker echo).
    pub echo_reject_count: u64,
    /// Count of chunks rejected by the RMS energy gate.
    pub energy_gate_reject_count: u64,
    /// True Acoustic Echo Cancellation is not integrated.
    pub aec_available: bool,
    pub aec_status: String,
    /// Energy gate threshold (RMS), NOT AEC.
    pub echo_gate_rms: f32,
}

struct TimingState {
    burst_started_at: Option<Instant>,
    last_onset_to_trigger_ms: Option<f64>,
    min_onset_to_trigger_ms: Option<f64>,
    max_onset_to_trigger_ms: Option<f64>,
    last_stop_latency_ms: Option<f64>,
    min_stop_latency_ms: Option<f64>,
    max_stop_latency_ms: Option<f64>,
    sum_stop_latency_ms: f64,
    stop_samples: u64,
    echo_reject_count: u64,
    energy_gate_reject_count: u64,
    last_frame_samples: usize,
    speech_frames_threshold: u64,
    echo_gate_rms: f32,
}

impl TimingState {
    fn new(speech_frames_threshold: u64, echo_gate_rms: f32) -> Self {
        Self {
            burst_started_at: None,
            last_onset_to_trigger_ms: None,
            min_onset_to_trigger_ms: None,
            max_onset_to_trigger_ms: None,
            last_stop_latency_ms: None,
            min_stop_latency_ms: None,
            max_stop_latency_ms: None,
            sum_stop_latency_ms: 0.0,
            stop_samples: 0,
            echo_reject_count: 0,
            energy_gate_reject_count: 0,
            last_frame_samples: DEFAULT_FRAME_SAMPLES,
            speech_frames_threshold,
            echo_gate_rms,
        }
    }

    fn record_stop_sample(&mut self, stop_ms: f64, onset_ms: Option<f64>) {
        self.last_stop_latency_ms = Some(stop_ms);
        self.min_stop_latency_ms = Some(self.min_stop_latency_ms.map_or(stop_ms, |v| v.min(stop_ms)));
        self.max_stop_latency_ms = Some(self.max_stop_latency_ms.map_or(stop_ms, |v| v.max(stop_ms)));
        self.sum_stop_latency_ms += stop_ms;
        self.stop_samples += 1;

        if let Some(o_ms) = onset_ms {
            self.last_onset_to_trigger_ms = Some(o_ms);
            self.min_onset_to_trigger_ms = Some(self.min_onset_to_trigger_ms.map_or(o_ms, |v| v.min(o_ms)));
            self.max_onset_to_trigger_ms = Some(self.max_onset_to_trigger_ms.map_or(o_ms, |v| v.max(o_ms)));
        }
    }
}

pub struct BargeInDetector {
    player: AudioPlayer,
    enabled: Arc<AtomicBool>,
    consecutive_speech_chunks: Arc<AtomicU64>,
    total_barge_in_count: Arc<AtomicU64>,
    sample_rate_hz: u32,
    timing: Arc<Mutex<TimingState>>,
}

impl BargeInDetector {
    pub fn new(player: AudioPlayer) -> Self {
        Self::with_config(player, DEFAULT_SAMPLE_RATE_HZ, 4, 0.035)
    }

    pub fn with_config(
        player: AudioPlayer,
        sample_rate_hz: u32,
        speech_frames_threshold: u64,
        echo_gate_rms: f32,
    ) -> Self {
        Self {
            player,
            enabled: Arc::new(AtomicBool::new(true)),
            consecutive_speech_chunks: Arc::new(AtomicU64::new(0)),
            total_barge_in_count: Arc::new(AtomicU64::new(0)),
            sample_rate_hz: sample_rate_hz.max(8_000),
            timing: Arc::new(Mutex::new(TimingState::new(
                speech_frames_threshold.clamp(1, 32),
                echo_gate_rms.clamp(0.001, 0.9),
            ))),
        }
    }

    pub fn configure(&self, speech_frames_threshold: u64, echo_gate_rms: f32) {
        if let Ok(mut t) = self.timing.lock() {
            t.speech_frames_threshold = speech_frames_threshold.clamp(1, 32);
            t.echo_gate_rms = echo_gate_rms.clamp(0.001, 0.9);
        }
    }

    pub fn reset_stats(&self) {
        self.total_barge_in_count.store(0, Ordering::SeqCst);
        self.consecutive_speech_chunks.store(0, Ordering::SeqCst);
        if let Ok(mut t) = self.timing.lock() {
            let frames = t.speech_frames_threshold;
            let rms = t.echo_gate_rms;
            *t = TimingState::new(frames, rms);
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::SeqCst);
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn get_barge_in_count(&self) -> u64 {
        self.total_barge_in_count.load(Ordering::SeqCst)
    }

    pub fn min_confirmation_window_ms(&self) -> f64 {
        let (frames, frame_samples) = self
            .timing
            .lock()
            .map(|t| (t.speech_frames_threshold, t.last_frame_samples.max(1)))
            .unwrap_or((4, DEFAULT_FRAME_SAMPLES));
        (frames as f64) * (frame_samples as f64) * 1000.0 / (self.sample_rate_hz as f64)
    }

    pub fn get_metrics(&self) -> BargeInMetrics {
        let t = self.timing.lock().unwrap();
        let min_confirmation_window_ms = (t.speech_frames_threshold as f64)
            * (t.last_frame_samples.max(1) as f64)
            * 1000.0
            / (self.sample_rate_hz as f64);
        let avg_stop_latency_ms = if t.stop_samples > 0 {
            Some(t.sum_stop_latency_ms / t.stop_samples as f64)
        } else {
            None
        };

        BargeInMetrics {
            enabled: self.is_enabled(),
            is_speaking: self.player.is_speaking(),
            barge_in_count: self.get_barge_in_count(),
            sample_rate_hz: self.sample_rate_hz,
            last_frame_samples: t.last_frame_samples,
            speech_frames_threshold: t.speech_frames_threshold,
            min_confirmation_window_ms,
            last_onset_to_trigger_ms: t.last_onset_to_trigger_ms,
            min_onset_to_trigger_ms: t.min_onset_to_trigger_ms,
            max_onset_to_trigger_ms: t.max_onset_to_trigger_ms,
            last_stop_latency_ms: t.last_stop_latency_ms,
            min_stop_latency_ms: t.min_stop_latency_ms,
            max_stop_latency_ms: t.max_stop_latency_ms,
            avg_stop_latency_ms,
            echo_reject_count: t.echo_reject_count,
            energy_gate_reject_count: t.energy_gate_reject_count,
            aec_available: false,
            aec_status: AEC_EVALUATION_STATUS.to_string(),
            echo_gate_rms: t.echo_gate_rms,
        }
    }

    /// Process incoming microphone chunk (16kHz PCM f32).
    /// When `vad_is_speech` is `Some(flag)`, BOTH VAD speech classification and the RMS energy gate
    /// must pass so loud non-speech speaker echo does not trigger barge-in.
    /// When `vad_is_speech` is `None` (VAD not initialized), falls back to the RMS energy gate alone.
    pub fn process_mic_chunk_with_vad_state(&self, chunk: &[f32], vad_is_speech: Option<bool>) -> bool {
        if !self.enabled.load(Ordering::Relaxed) {
            return false;
        }

        if !self.player.is_speaking() {
            self.consecutive_speech_chunks.store(0, Ordering::Relaxed);
            if let Ok(mut t) = self.timing.lock() {
                t.burst_started_at = None;
            }
            return false;
        }

        if chunk.is_empty() {
            return false;
        }

        let (threshold_frames, gate_rms) = {
            let mut t = self.timing.lock().unwrap();
            t.last_frame_samples = chunk.len();
            (t.speech_frames_threshold, t.echo_gate_rms)
        };

        let sum_sq: f32 = chunk.iter().map(|&s| s * s).sum();
        let rms = (sum_sq / chunk.len() as f32).sqrt();

        let is_user_speech = match vad_is_speech {
            Some(true) if rms > gate_rms => true,
            Some(true) => {
                if let Ok(mut t) = self.timing.lock() {
                    t.energy_gate_reject_count += 1;
                }
                false
            }
            Some(false) => {
                if rms > gate_rms {
                    if let Ok(mut t) = self.timing.lock() {
                        t.echo_reject_count += 1;
                    }
                }
                false
            }
            None if rms > gate_rms => true,
            None => {
                if let Ok(mut t) = self.timing.lock() {
                    t.energy_gate_reject_count += 1;
                }
                false
            }
        };

        if is_user_speech {
            let now = Instant::now();
            if let Ok(mut t) = self.timing.lock() {
                if t.burst_started_at.is_none() {
                    t.burst_started_at = Some(now);
                }
            }

            let count = self.consecutive_speech_chunks.fetch_add(1, Ordering::SeqCst) + 1;
            if count >= threshold_frames {
                let stop_started = Instant::now();
                self.player.stop();
                let stop_ms = stop_started.elapsed().as_secs_f64() * 1000.0;

                if let Ok(mut t) = self.timing.lock() {
                    let onset_ms = t
                        .burst_started_at
                        .take()
                        .map(|start| start.elapsed().as_secs_f64() * 1000.0);
                    t.record_stop_sample(stop_ms, onset_ms);
                }

                self.consecutive_speech_chunks.store(0, Ordering::SeqCst);
                self.total_barge_in_count.fetch_add(1, Ordering::SeqCst);
                return true;
            }
        } else {
            let current = self.consecutive_speech_chunks.load(Ordering::Relaxed);
            if current > 0 {
                let next = current.saturating_sub(1);
                self.consecutive_speech_chunks.store(next, Ordering::Relaxed);
                if next == 0 {
                    if let Ok(mut t) = self.timing.lock() {
                        t.burst_started_at = None;
                    }
                }
            }
        }

        false
    }

    /// Backwards-compatible wrapper when callers pass an explicit VAD boolean.
    pub fn process_mic_chunk(&self, chunk: &[f32], vad_is_speech: bool) -> bool {
        self.process_mic_chunk_with_vad_state(chunk, Some(vad_is_speech))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_barge_in_interruption_and_metrics() {
        let player = AudioPlayer::new();
        let detector = BargeInDetector::new(player.clone());

        let metrics = detector.get_metrics();
        assert!(!metrics.aec_available);
        assert!(metrics.aec_status.contains("not_integrated"));
        // 4 frames * 512 samples / 16000 Hz = 128 ms
        assert!((metrics.min_confirmation_window_ms - 128.0).abs() < 0.01);

        // When player is not speaking, microphone chunks do not trigger barge-in
        let loud_chunk = vec![0.1f32; 512];
        assert!(!detector.process_mic_chunk(&loud_chunk, true));

        // When player is speaking
        player.play_samples(vec![0.0f32; 16000], 16000).ok();

        // Loud non-speech echo (vad=false) must NOT trigger barge-in and counts echo rejects
        for _ in 0..6 {
            assert!(!detector.process_mic_chunk(&loud_chunk, false));
        }
        assert!(player.is_speaking());
        assert_eq!(detector.get_metrics().echo_reject_count, 6);

        // Low-energy noise (vad=true, RMS below gate) counts energy gate rejects
        let quiet_chunk = vec![0.01f32; 512];
        assert!(!detector.process_mic_chunk(&quiet_chunk, true));
        assert_eq!(detector.get_metrics().energy_gate_reject_count, 1);

        // Real speech chunks above energy gate
        for _ in 0..3 {
            assert!(!detector.process_mic_chunk(&loud_chunk, true));
        }
        assert!(detector.process_mic_chunk(&loud_chunk, true));
        assert_eq!(detector.get_barge_in_count(), 1);
        assert!(!player.is_speaking());

        let after = detector.get_metrics();
        assert!(after.last_stop_latency_ms.is_some());
        assert!(after.avg_stop_latency_ms.is_some());
        assert!(after.last_onset_to_trigger_ms.is_some());

        // Reset clears counters while preserving config
        detector.reset_stats();
        let reset = detector.get_metrics();
        assert_eq!(reset.barge_in_count, 0);
        assert_eq!(reset.echo_reject_count, 0);
        assert_eq!(reset.energy_gate_reject_count, 0);
        assert!(reset.last_stop_latency_ms.is_none());
    }

    #[test]
    fn test_barge_in_frame_sizes_and_energy_gate_fallback() {
        let player = AudioPlayer::new();
        let detector = BargeInDetector::new(player.clone());

        for (frame_len, expected_ms) in [(256usize, 64.0), (512, 128.0), (1024, 256.0)] {
            player.play_samples(vec![0.0f32; 16000], 16000).ok();
            let chunk = vec![0.001f32; frame_len];
            detector.process_mic_chunk_with_vad_state(&chunk, None);
            assert!((detector.min_confirmation_window_ms() - expected_ms).abs() < 0.01);
        }

        // Trigger via energy-gate fallback without VAD
        let loud_chunk = vec![0.1f32; 512];
        for _ in 0..3 {
            assert!(!detector.process_mic_chunk_with_vad_state(&loud_chunk, None));
        }
        assert!(detector.process_mic_chunk_with_vad_state(&loud_chunk, None));
    }

    #[test]
    fn test_barge_in_configure_and_disable() {
        let player = AudioPlayer::new();
        let detector = BargeInDetector::new(player.clone());
        detector.configure(2, 0.05);
        player.play_samples(vec![0.0f32; 16000], 16000).ok();

        detector.set_enabled(false);
        assert!(!detector.process_mic_chunk(&vec![0.2f32; 512], true));
        assert!(!detector.process_mic_chunk(&vec![0.2f32; 512], true));

        detector.set_enabled(true);
        assert!(!detector.process_mic_chunk(&vec![0.2f32; 512], true));
        assert!(detector.process_mic_chunk(&vec![0.2f32; 512], true));
        assert_eq!(detector.get_barge_in_count(), 1);
    }
}
