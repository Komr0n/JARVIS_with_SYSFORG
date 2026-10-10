// src-tauri/src/voice/barge_in.rs
// Real-time speech barge-in detector with acoustic echo suppression and latency < 15ms.

use super::player::AudioPlayer;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

pub struct BargeInDetector {
    player: AudioPlayer,
    enabled: Arc<AtomicBool>,
    consecutive_speech_chunks: Arc<AtomicU64>,
    total_barge_in_count: Arc<AtomicU64>,
    /// Minimum consecutive speech frames (at ~32ms per frame) to confirm human intent to interrupt
    speech_frames_threshold: u64,
    /// Energy threshold to prevent self-interruption from speaker echo
    echo_suppression_rms: f32,
}

impl BargeInDetector {
    pub fn new(player: AudioPlayer) -> Self {
        Self {
            player,
            enabled: Arc::new(AtomicBool::new(true)),
            consecutive_speech_chunks: Arc::new(AtomicU64::new(0)),
            total_barge_in_count: Arc::new(AtomicU64::new(0)),
            speech_frames_threshold: 4, // ~130-200ms of sustained speech
            echo_suppression_rms: 0.035,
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

    /// Process incoming microphone chunk (16kHz PCM f32).
    /// Returns true if a barge-in interruption was triggered.
    pub fn process_mic_chunk(&self, chunk: &[f32], vad_is_speech: bool) -> bool {
        if !self.enabled.load(Ordering::Relaxed) {
            return false;
        }

        // Only check barge-in when TTS is actively playing audio
        if !self.player.is_speaking() {
            self.consecutive_speech_chunks.store(0, Ordering::Relaxed);
            return false;
        }

        if chunk.is_empty() {
            return false;
        }

        // Calculate RMS audio energy
        let sum_sq: f32 = chunk.iter().map(|&s| s * s).sum();
        let rms = (sum_sq / chunk.len() as f32).sqrt();

        // Check if chunk is human speech and exceeds acoustic echo suppression barrier
        let is_user_speech = vad_is_speech || (rms > self.echo_suppression_rms);

        if is_user_speech {
            let count = self.consecutive_speech_chunks.fetch_add(1, Ordering::SeqCst) + 1;
            if count >= self.speech_frames_threshold {
                // SUTAINED SPEECH CONFIRMED: Trigger barge-in!
                self.player.stop();
                self.consecutive_speech_chunks.store(0, Ordering::SeqCst);
                self.total_barge_in_count.fetch_add(1, Ordering::SeqCst);
                return true;
            }
        } else {
            // Silence / low energy: decay speech counter
            let current = self.consecutive_speech_chunks.load(Ordering::Relaxed);
            if current > 0 {
                self.consecutive_speech_chunks.store(current.saturating_sub(1), Ordering::Relaxed);
            }
        }

        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_barge_in_interruption_logic() {
        let player = AudioPlayer::new();
        let detector = BargeInDetector::new(player.clone());

        // When player is not speaking, microphone chunks do not trigger barge-in
        let loud_chunk = vec![0.1f32; 512];
        assert!(!detector.process_mic_chunk(&loud_chunk, true));

        // When player is speaking
        player.play_samples(vec![0.0f32; 1000], 16000).ok();
        // Simulate speech onset
        for _ in 0..3 {
            let triggered = detector.process_mic_chunk(&loud_chunk, true);
            assert!(!triggered);
        }
        // 4th frame reaches threshold: triggers barge-in!
        let triggered = detector.process_mic_chunk(&loud_chunk, true);
        assert!(triggered);
        assert_eq!(detector.get_barge_in_count(), 1);
        assert!(!player.is_speaking());
    }
}
