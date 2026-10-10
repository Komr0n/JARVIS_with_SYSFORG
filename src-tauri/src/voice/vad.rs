// src-tauri/src/voice/vad.rs
// Silero VAD state machine using sherpa-rs bindings.
// Replaces naive volume thresholding with deep-learning voice activity detection.

use sherpa_rs::silero_vad::{SileroVad, SileroVadConfig};
use std::path::Path;

pub struct VoiceActivityDetector {
    vad: Option<SileroVad>,
    in_speech: bool,
    window_size: usize,
}

impl VoiceActivityDetector {
    /// Initialize Silero VAD from an ONNX model file.
    pub fn new(model_path: &Path) -> Result<Self, String> {
        if !model_path.exists() {
            return Err(format!("Silero VAD model not found at {:?}", model_path));
        }

        let config = SileroVadConfig {
            model: model_path.to_string_lossy().to_string(),
            min_silence_duration: 0.5, // 500 ms of silence to declare end of speech
            min_speech_duration: 0.25, // 250 ms of speech to declare start
            max_speech_duration: 15.0, // 15 seconds max command length
            threshold: 0.5,           // Probability threshold
            sample_rate: 16_000,
            window_size: 512,         // 512 samples = 32ms @ 16kHz
            provider: None,
            num_threads: Some(1),
            debug: false,
        };

        // 10.0 seconds buffer size
        let vad = SileroVad::new(config, 10.0)
            .map_err(|e| format!("Failed to create Silero VAD: {}", e))?;

        Ok(Self {
            vad: Some(vad),
            in_speech: false,
            window_size: 512,
        })
    }

    /// Process a window of audio samples (16 kHz f32).
    /// Returns (is_speech_active, speech_started, speech_ended).
    pub fn process_chunk(&mut self, chunk: &[f32]) -> (bool, bool, bool) {
        let Some(vad) = self.vad.as_mut() else {
            return (false, false, false);
        };

        if chunk.len() < self.window_size {
            return (self.in_speech, false, false);
        }

        vad.accept_waveform(chunk.to_vec());
        let is_speech = vad.is_speech();
        let mut started = false;
        let mut ended = false;

        if is_speech && !self.in_speech {
            self.in_speech = true;
            started = true;
        } else if !is_speech && self.in_speech {
            self.in_speech = false;
            ended = true;
        }

        (is_speech, started, ended)
    }

    pub fn is_in_speech(&self) -> bool {
        self.in_speech
    }

    pub fn reset(&mut self) {
        if let Some(vad) = self.vad.as_mut() {
            vad.clear();
        }
        self.in_speech = false;
    }
}
