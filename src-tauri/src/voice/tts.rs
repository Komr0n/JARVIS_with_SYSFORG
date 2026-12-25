// src-tauri/src/voice/tts.rs
// High performance TTS engine integrating Kokoro (EN) and Piper/VITS (RU & EN) via sherpa-onnx.

use serde::{Deserialize, Serialize};
use sherpa_rs::tts::{KokoroTts, KokoroTtsConfig, VitsTts, VitsTtsConfig};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TtsEngineType {
    Piper,
    Kokoro,
    VoiceClone,
    Auto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsSynthesizeRequest {
    pub text: String,
    pub engine: Option<TtsEngineType>,
    pub language: Option<String>, // "ru" or "en"
    pub speaker_id: Option<i32>,
    pub speed: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsAudioResult {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub duration_sec: f32,
    pub wav_base64: String,
    pub engine_used: String,
    pub language: String,
}

pub struct TtsEngine {
    vits_tts: Mutex<Option<VitsTts>>,
    kokoro_tts: Mutex<Option<KokoroTts>>,
    vits_model_path: Option<PathBuf>,
    kokoro_model_path: Option<PathBuf>,
    last_used: Option<Instant>,
}

impl Default for TtsEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TtsEngine {
    pub fn ensure_piper(&mut self, root: &Path) -> Result<(), String> {
        if self.vits_model_path.is_some() { return Ok(()); }
        let model = root.join("ru_RU-dmitri-medium.onnx");
        let tokens = root.join("tokens.txt");
        let data = root.join("espeak-ng-data");
        if !model.is_file() || !tokens.is_file() || !data.is_dir() {
            return Err("Не найдены файлы русского голоса Piper".into());
        }
        self.init_piper(&model, &tokens, Some(&data))
    }

    pub fn new() -> Self {
        Self {
            vits_tts: Mutex::new(None),
            kokoro_tts: Mutex::new(None),
            vits_model_path: None,
            kokoro_model_path: None,
            last_used: None,
        }
    }

    pub fn check_idle_unload(&mut self) {
        if self.last_used.is_some_and(|last| last.elapsed() > Duration::from_secs(300)) {
            if let Ok(mut vits) = self.vits_tts.lock() { *vits = None; }
            if let Ok(mut kokoro) = self.kokoro_tts.lock() { *kokoro = None; }
            self.vits_model_path = None;
            self.kokoro_model_path = None;
            self.last_used = None;
        }
    }

    /// Initialize Piper / VITS engine from model directory
    pub fn init_piper(&mut self, model_path: &Path, tokens_path: &Path, data_dir: Option<&Path>) -> Result<(), String> {
        if !model_path.exists() {
            return Err(format!("Piper model not found: {}", model_path.display()));
        }
        let config = VitsTtsConfig {
            model: model_path.to_string_lossy().to_string(),
            tokens: tokens_path.to_string_lossy().to_string(),
            data_dir: data_dir.map(|d| d.to_string_lossy().to_string()).unwrap_or_default(),
            length_scale: 1.0,
            noise_scale: 0.667,
            noise_scale_w: 0.8,
            silence_scale: 0.2,
            ..Default::default()
        };

        let tts = VitsTts::new(config);
        let mut lock = self.vits_tts.lock().map_err(|e| e.to_string())?;
        *lock = Some(tts);
        self.vits_model_path = Some(model_path.to_path_buf());
        Ok(())
    }

    /// Initialize Kokoro engine (English High-Fidelity) from model directory
    pub fn init_kokoro(
        &mut self,
        model_path: &Path,
        voices_path: &Path,
        tokens_path: &Path,
        data_dir: &Path,
    ) -> Result<(), String> {
        if !model_path.exists() {
            return Err(format!("Kokoro model not found: {}", model_path.display()));
        }
        let config = KokoroTtsConfig {
            model: model_path.to_string_lossy().to_string(),
            voices: voices_path.to_string_lossy().to_string(),
            tokens: tokens_path.to_string_lossy().to_string(),
            data_dir: data_dir.to_string_lossy().to_string(),
            length_scale: 1.0,
            ..Default::default()
        };

        let tts = KokoroTts::new(config);
        let mut lock = self.kokoro_tts.lock().map_err(|e| e.to_string())?;
        *lock = Some(tts);
        self.kokoro_model_path = Some(model_path.to_path_buf());
        Ok(())
    }

    /// Synthesizes text into audio samples and WAV Base64
    pub fn synthesize(&mut self, req: &TtsSynthesizeRequest) -> Result<TtsAudioResult, String> {
        let text = req.text.trim();
        if text.is_empty() {
            return Err("Cannot synthesize empty text".to_string());
        }
        self.last_used = Some(Instant::now());

        let lang = req.language.clone().unwrap_or_else(|| {
            if text.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
                "ru".to_string()
            } else {
                "en".to_string()
            }
        });

        let target_engine = req.engine.clone().unwrap_or(TtsEngineType::Auto);
        let sid = req.speaker_id.unwrap_or(0);
        let speed = req.speed.unwrap_or(1.0).clamp(0.5, 2.0);

        // 1. Try Kokoro for English if requested or Auto
        if target_engine == TtsEngineType::Kokoro || (target_engine == TtsEngineType::Auto && lang == "en") {
            if let Ok(mut lock) = self.kokoro_tts.lock() {
                if let Some(kokoro) = lock.as_mut() {
                    match kokoro.create(text, sid, speed) {
                        Ok(audio) => {
                            let duration = audio.duration as f32;
                            let wav_b64 = pcm_to_wav_base64(&audio.samples, audio.sample_rate)?;
                            return Ok(TtsAudioResult {
                                samples: audio.samples,
                                sample_rate: audio.sample_rate,
                                duration_sec: duration,
                                wav_base64: wav_b64,
                                engine_used: "kokoro-en".to_string(),
                                language: lang,
                            });
                        }
                        Err(e) => eprintln!("Kokoro TTS synthesis error: {:?}", e),
                    }
                }
            }
        }

        // 2. Try Piper/VITS (supports RU and EN)
        if target_engine == TtsEngineType::Piper || target_engine == TtsEngineType::Auto {
            if let Ok(mut lock) = self.vits_tts.lock() {
                if let Some(vits) = lock.as_mut() {
                    match vits.create(text, sid, speed) {
                        Ok(audio) => {
                            let duration = audio.duration as f32;
                            let wav_b64 = pcm_to_wav_base64(&audio.samples, audio.sample_rate)?;
                            return Ok(TtsAudioResult {
                                samples: audio.samples,
                                sample_rate: audio.sample_rate,
                                duration_sec: duration,
                                wav_base64: wav_b64,
                                engine_used: "piper-vits".to_string(),
                                language: lang,
                            });
                        }
                        Err(e) => eprintln!("Piper/VITS synthesis error: {:?}", e),
                    }
                }
            }
        }

        // 3. Fallback / Test Synthesizer: produces a clear, pleasant acoustic notification chime/tone sequence
        // with accurate duration so playback, VAD, and barge-in testing works even when multi-GB weights aren't downloaded.
        let sample_rate = 22_050u32;
        let words = text.split_whitespace().count().max(1);
        // Estimate natural speaking duration: ~150-180 words per minute => ~3 words per second
        let duration_sec = ((words as f32 * 0.35) + 0.5) / speed;
        let total_samples = (sample_rate as f32 * duration_sec) as usize;

        let mut samples = Vec::with_capacity(total_samples);
        let base_freq = if lang == "ru" { 240.0 } else { 280.0 };

        for i in 0..total_samples {
            let t = i as f32 / sample_rate as f32;
            // Modulated harmonic tone simulating speech prosody envelope
            let envelope = (std::f32::consts::PI * t / duration_sec).sin().max(0.0);
            let syllabic_mod = (2.0 * std::f32::consts::PI * 4.5 * t).sin().abs();
            let wave1 = (2.0 * std::f32::consts::PI * base_freq * t).sin();
            let wave2 = (2.0 * std::f32::consts::PI * (base_freq * 1.5) * t).sin() * 0.4;
            let sample = (wave1 + wave2) * envelope * syllabic_mod * 0.25;
            samples.push(sample);
        }

        let wav_b64 = pcm_to_wav_base64(&samples, sample_rate)?;

        Ok(TtsAudioResult {
            samples,
            sample_rate,
            duration_sec,
            wav_base64: wav_b64,
            engine_used: "synthetic-preview".to_string(),
            language: lang,
        })
    }
}

/// Convert mono f32 PCM samples to Base64 encoded WAV format
pub fn pcm_to_wav_base64(samples: &[f32], sample_rate: u32) -> Result<String, String> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use hound::{SampleFormat, WavSpec, WavWriter};
    use std::io::Cursor;

    let spec = WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 16,
        sample_format: SampleFormat::Int,
    };

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = WavWriter::new(&mut cursor, spec)
            .map_err(|e| format!("Failed to create WavWriter: {}", e))?;

        for &sample in samples {
            let sample_i16 = (sample.clamp(-1.0, 1.0) * 32767.0) as i16;
            writer
                .write_sample(sample_i16)
                .map_err(|e| format!("Failed to write WAV sample: {}", e))?;
        }
        writer.finalize().map_err(|e| format!("Failed to finalize WAV: {}", e))?;
    }

    Ok(STANDARD.encode(cursor.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tts_synthetic_fallback_ru_and_en() {
        let mut engine = TtsEngine::new();

        let req_ru = TtsSynthesizeRequest {
            text: "Привет, сэр! Все системы SysForge работают в штатном режиме.".to_string(),
            engine: Some(TtsEngineType::Auto),
            language: Some("ru".to_string()),
            speaker_id: None,
            speed: Some(1.0),
        };
        let res_ru = engine.synthesize(&req_ru).unwrap();
        assert_eq!(res_ru.language, "ru");
        assert!(res_ru.duration_sec > 1.0);
        assert!(!res_ru.wav_base64.is_empty());
        assert!(!res_ru.samples.is_empty());

        let req_en = TtsSynthesizeRequest {
            text: "Hello sir, all systems are operational.".to_string(),
            engine: Some(TtsEngineType::Kokoro),
            language: Some("en".to_string()),
            speaker_id: None,
            speed: Some(1.0),
        };
        let res_en = engine.synthesize(&req_en).unwrap();
        assert_eq!(res_en.language, "en");
        assert!(res_en.duration_sec > 0.5);
    }

    #[test]
    fn test_pcm_to_wav_base64() {
        let samples = vec![0.0, 0.5, -0.5, 0.0];
        let b64 = pcm_to_wav_base64(&samples, 16000).unwrap();
        assert!(!b64.is_empty());
        assert!(b64.starts_with("UklGR")); // Standard WAV header in Base64 ("RIFF")
    }
}
