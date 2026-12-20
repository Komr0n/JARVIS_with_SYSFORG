use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};
use sherpa_rs::moonshine::{MoonshineConfig, MoonshineRecognizer};
use sherpa_rs::sense_voice::{SenseVoiceConfig, SenseVoiceRecognizer};
use sherpa_rs::whisper::{WhisperConfig, WhisperRecognizer};
use sherpa_rs::zipformer::{ZipFormer, ZipFormerConfig};
use sherpa_rs::sherpa_rs_sys as ffi;
use std::ffi::{CStr, CString};

// GigaAM is a NeMo CTC model. The C API supports it directly.
struct GigaRecognizer(*const ffi::SherpaOnnxOfflineRecognizer);
unsafe impl Send for GigaRecognizer {}

impl GigaRecognizer {
    fn new(model: &Path, tokens: &Path) -> Result<Self, SttError> {
        let model = CString::new(model.to_string_lossy().as_bytes()).map_err(|e| SttError::InitError(e.to_string()))?;
        let tokens = CString::new(tokens.to_string_lossy().as_bytes()).map_err(|e| SttError::InitError(e.to_string()))?;
        let cpu = CString::new("cpu").unwrap();
        let greedy = CString::new("greedy_search").unwrap();
        unsafe {
            let mut config: ffi::SherpaOnnxOfflineRecognizerConfig = std::mem::zeroed();
            config.feat_config.sample_rate = 16000;
            config.feat_config.feature_dim = 80;
            config.model_config.nemo_ctc.model = model.as_ptr();
            config.model_config.tokens = tokens.as_ptr();
            config.model_config.provider = cpu.as_ptr();
            config.model_config.num_threads = 4;
            config.decoding_method = greedy.as_ptr();
            let ptr = ffi::SherpaOnnxCreateOfflineRecognizer(&config);
            if ptr.is_null() { return Err(SttError::InitError("GigaAM initialization failed".into())); }
            Ok(Self(ptr))
        }
    }

    fn transcribe(&self, samples: &[f32]) -> String {
        unsafe {
            let stream = ffi::SherpaOnnxCreateOfflineStream(self.0);
            if stream.is_null() { return String::new(); }
            ffi::SherpaOnnxAcceptWaveformOffline(stream, 16000, samples.as_ptr(), samples.len() as i32);
            ffi::SherpaOnnxDecodeOfflineStream(self.0, stream);
            let result = ffi::SherpaOnnxGetOfflineStreamResult(stream);
            let text = if result.is_null() || (*result).text.is_null() { String::new() }
                else { CStr::from_ptr((*result).text).to_string_lossy().into_owned() };
            if !result.is_null() { ffi::SherpaOnnxDestroyOfflineRecognizerResult(result); }
            ffi::SherpaOnnxDestroyOfflineStream(stream);
            text
        }
    }
}
impl Drop for GigaRecognizer {
    fn drop(&mut self) { unsafe { ffi::SherpaOnnxDestroyOfflineRecognizer(self.0) } }
}

use super::hallucinations::{clean_transcript, is_hallucination};

#[derive(Debug)]
pub enum SttError {
    NoModelLoaded,
    FileNotFound(String),
    InitError(String),
    TranscriptionError(String),
}

impl fmt::Display for SttError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SttError::NoModelLoaded => write!(f, "No model loaded in STT engine"),
            SttError::FileNotFound(p) => write!(f, "Model file not found: {}", p),
            SttError::InitError(msg) => write!(f, "Sherpa initialization error: {}", msg),
            SttError::TranscriptionError(msg) => write!(f, "Transcription error: {}", msg),
        }
    }
}

impl std::error::Error for SttError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum SttModelConfig {
    GigaAM { model: PathBuf, tokens: PathBuf },
    Whisper {
        encoder: PathBuf,
        decoder: PathBuf,
        tokens: PathBuf,
        #[serde(default = "default_whisper_lang")]
        language: String,
    },
    SenseVoice {
        model: PathBuf,
        tokens: PathBuf,
        #[serde(default = "default_auto_lang")]
        language: String,
        #[serde(default = "default_true")]
        use_itn: bool,
    },
    ZipFormer {
        encoder: PathBuf,
        decoder: PathBuf,
        joiner: PathBuf,
        tokens: PathBuf,
    },
    Moonshine {
        preprocessor: PathBuf,
        encoder: PathBuf,
        uncached_decoder: PathBuf,
        cached_decoder: PathBuf,
        tokens: PathBuf,
    },
}

fn default_whisper_lang() -> String {
    "ru".to_string()
}

fn default_auto_lang() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

enum ActiveRecognizer {
    GigaAM(GigaRecognizer),
    Whisper(WhisperRecognizer),
    SenseVoice(SenseVoiceRecognizer),
    ZipFormer(ZipFormer),
    Moonshine(MoonshineRecognizer),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranscriptionOutput {
    pub raw_text: String,
    pub clean_text: String,
    pub is_hallucination: bool,
    pub latency_ms: u64,
}

pub struct SttEngine {
    recognizer: Option<ActiveRecognizer>,
    loaded_config: Option<SttModelConfig>,
    last_used: Option<Instant>,
    idle_timeout: Duration,
}

impl Default for SttEngine {
    fn default() -> Self {
        Self::new(Duration::from_secs(300)) // 5 minute default idle unload
    }
}

/// Prepare 16 kHz mono audio for Whisper/ASR:
/// 1. Check for pure silence.
/// 2. Trim leading/trailing silence while preserving a 150ms margin around speech.
/// 3. Gently peak-normalize quiet microphone input without amplifying silence.
fn preprocess_audio_for_asr(sample_rate: u32, samples: &[f32]) -> Option<Vec<f32>> {
    if samples.is_empty() {
        return None;
    }

    let frame_len = ((sample_rate as usize) / 50).max(1); // 20ms frames
    let margin_samples = ((sample_rate as usize) * 15) / 100; // 150ms guard margin

    // Compute overall peak & RMS
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt() as f32;

    // Discard pure digital silence, mouse clicks, or ultra-quiet background hum
    if peak < 0.018 || rms < 0.004 {
        return None;
    }

    // Dynamic frame threshold: above noise floor, below quiet speech
    let frame_threshold = (peak * 0.05).clamp(0.008, 0.03);
    let mut start_idx = 0usize;
    let mut end_idx = samples.len();

    let mut found_start = false;
    for (frame_i, chunk) in samples.chunks(frame_len).enumerate() {
        let f_rms = (chunk.iter().map(|&s| (s * s) as f64).sum::<f64>() / chunk.len() as f64).sqrt() as f32;
        if f_rms >= frame_threshold {
            start_idx = (frame_i * frame_len).saturating_sub(margin_samples);
            found_start = true;
            break;
        }
    }
    if !found_start {
        return None;
    }

    let total_frames = (samples.len() + frame_len - 1) / frame_len;
    for frame_i in (0..total_frames).rev() {
        let s = frame_i * frame_len;
        let e = (s + frame_len).min(samples.len());
        let chunk = &samples[s..e];
        let f_rms = (chunk.iter().map(|&x| (x * x) as f64).sum::<f64>() / chunk.len() as f64).sqrt() as f32;
        if f_rms >= frame_threshold {
            end_idx = (e + margin_samples).min(samples.len());
            break;
        }
    }

    // Require at least 300ms of speech after trimming so breaths/clicks never hit Whisper
    if end_idx <= start_idx || (end_idx - start_idx) < (sample_rate as usize * 3 / 10) {
        return None;
    }

    let mut processed = samples[start_idx..end_idx].to_vec();

    // Gently normalize quiet speech up to ~0.7 peak (max 12x gain so noise doesn't explode)
    let trimmed_peak = processed.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
    if trimmed_peak > 0.01 && trimmed_peak < 0.5 {
        let gain = (0.7 / trimmed_peak).min(12.0);
        for x in &mut processed {
            *x = (*x * gain).clamp(-1.0, 1.0);
        }
    }

    Some(processed)
}

impl SttEngine {
    pub fn new(idle_timeout: Duration) -> Self {
        Self {
            recognizer: None,
            loaded_config: None,
            last_used: None,
            idle_timeout,
        }
    }

    /// Check if a model is currently loaded in memory
    pub fn is_loaded(&self) -> bool {
        self.recognizer.is_some()
    }

    /// Explicitly unload the active recognizer to reclaim VRAM / system RAM
    pub fn unload(&mut self) {
        if self.recognizer.is_some() {
            eprintln!("[SttEngine] Unloading STT model to free memory");
            self.recognizer = None;
            self.loaded_config = None;
            self.last_used = None;
        }
    }

    /// Check if idle timeout has expired and unload model if needed
    pub fn check_idle_unload(&mut self) -> bool {
        if let Some(last) = self.last_used {
            if last.elapsed() > self.idle_timeout && self.recognizer.is_some() {
                eprintln!(
                    "[SttEngine] Model has been idle for {:?}. Auto-unloading.",
                    last.elapsed()
                );
                self.unload();
                return true;
            }
        }
        false
    }

    fn verify_path(path: &Path) -> Result<String, SttError> {
        if !path.exists() {
            return Err(SttError::FileNotFound(path.display().to_string()));
        }
        Ok(path.to_string_lossy().to_string())
    }

    /// Load or switch model config
    pub fn load_model(&mut self, config: SttModelConfig) -> Result<(), SttError> {
        self.unload();

        let recognizer = match &config {
            SttModelConfig::GigaAM { model, tokens } => {
                Self::verify_path(model)?;
                Self::verify_path(tokens)?;
                ActiveRecognizer::GigaAM(GigaRecognizer::new(model, tokens)?)
            }
            SttModelConfig::Whisper {
                encoder,
                decoder,
                tokens,
                language,
            } => {
                let enc_str = Self::verify_path(encoder)?;
                let dec_str = Self::verify_path(decoder)?;
                let tok_str = Self::verify_path(tokens)?;

                let mut w_cfg = WhisperConfig::default();
                w_cfg.encoder = enc_str;
                w_cfg.decoder = dec_str;
                w_cfg.tokens = tok_str;
                w_cfg.language = language.clone();
                // sherpa-onnx recommends 300 frames for multilingual models (e.g. ru) and 50 for English
                w_cfg.tail_paddings = Some(if language.starts_with("en") { 50 } else { 300 });
                let threads = std::thread::available_parallelism()
                    .map(|n| n.get().clamp(2, 6) as i32)
                    .unwrap_or(4);
                w_cfg.num_threads = Some(threads);

                let r = WhisperRecognizer::new(w_cfg)
                    .map_err(|e| SttError::InitError(format!("Whisper init failed: {}", e)))?;
                ActiveRecognizer::Whisper(r)
            }
            SttModelConfig::SenseVoice {
                model,
                tokens,
                language,
                use_itn,
            } => {
                let model_str = Self::verify_path(model)?;
                let tok_str = Self::verify_path(tokens)?;

                let mut sv_cfg = SenseVoiceConfig::default();
                sv_cfg.model = model_str;
                sv_cfg.tokens = tok_str;
                sv_cfg.language = language.clone();
                sv_cfg.use_itn = *use_itn;
                sv_cfg.num_threads = Some(2);

                let r = SenseVoiceRecognizer::new(sv_cfg)
                    .map_err(|e| SttError::InitError(format!("SenseVoice init failed: {}", e)))?;
                ActiveRecognizer::SenseVoice(r)
            }
            SttModelConfig::ZipFormer {
                encoder,
                decoder,
                joiner,
                tokens,
            } => {
                let enc_str = Self::verify_path(encoder)?;
                let dec_str = Self::verify_path(decoder)?;
                let join_str = Self::verify_path(joiner)?;
                let tok_str = Self::verify_path(tokens)?;

                let mut z_cfg = ZipFormerConfig::default();
                z_cfg.encoder = enc_str;
                z_cfg.decoder = dec_str;
                z_cfg.joiner = join_str;
                z_cfg.tokens = tok_str;
                z_cfg.num_threads = Some(2);

                let r = ZipFormer::new(z_cfg)
                    .map_err(|e| SttError::InitError(format!("ZipFormer init failed: {}", e)))?;
                ActiveRecognizer::ZipFormer(r)
            }
            SttModelConfig::Moonshine {
                preprocessor,
                encoder,
                uncached_decoder,
                cached_decoder,
                tokens,
            } => {
                let prep_str = Self::verify_path(preprocessor)?;
                let enc_str = Self::verify_path(encoder)?;
                let uncache_str = Self::verify_path(uncached_decoder)?;
                let cache_str = Self::verify_path(cached_decoder)?;
                let tok_str = Self::verify_path(tokens)?;

                let mut m_cfg = MoonshineConfig::default();
                m_cfg.preprocessor = prep_str;
                m_cfg.encoder = enc_str;
                m_cfg.uncached_decoder = uncache_str;
                m_cfg.cached_decoder = cache_str;
                m_cfg.tokens = tok_str;
                m_cfg.num_threads = Some(2);

                let r = MoonshineRecognizer::new(m_cfg)
                    .map_err(|e| SttError::InitError(format!("Moonshine init failed: {}", e)))?;
                ActiveRecognizer::Moonshine(r)
            }
        };

        self.recognizer = Some(recognizer);
        self.loaded_config = Some(config);
        self.last_used = Some(Instant::now());
        eprintln!("[SttEngine] Model successfully loaded");
        Ok(())
    }

    /// Transcribe 16 kHz mono f32 samples
    pub fn transcribe(
        &mut self,
        sample_rate: u32,
        samples: &[f32],
    ) -> Result<TranscriptionOutput, SttError> {
        let recognizer = self.recognizer.as_mut().ok_or(SttError::NoModelLoaded)?;

        let start = Instant::now();
        let Some(prepared) = preprocess_audio_for_asr(sample_rate, samples) else {
            return Ok(TranscriptionOutput {
                raw_text: String::new(),
                clean_text: String::new(),
                is_hallucination: true,
                latency_ms: start.elapsed().as_millis() as u64,
            });
        };

        let raw_text = match recognizer {
            ActiveRecognizer::GigaAM(giga) => giga.transcribe(&prepared),
            ActiveRecognizer::Whisper(w) => {
                let res = w.transcribe(sample_rate, &prepared);
                res.text
            }
            ActiveRecognizer::SenseVoice(sv) => {
                let res = sv.transcribe(sample_rate, &prepared);
                res.text
            }
            ActiveRecognizer::ZipFormer(zf) => {
                zf.decode(sample_rate, prepared)
            }
            ActiveRecognizer::Moonshine(ms) => {
                let res = ms.transcribe(sample_rate, &prepared);
                res.text
            }
        };

        let latency_ms = start.elapsed().as_millis() as u64;
        self.last_used = Some(Instant::now());

        let hallucination = is_hallucination(&raw_text);
        let clean_text = clean_transcript(&raw_text).unwrap_or_default();

        Ok(TranscriptionOutput {
            raw_text,
            clean_text,
            is_hallucination: hallucination,
            latency_ms,
        })
    }
}
