use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};
use sherpa_rs::moonshine::{MoonshineConfig, MoonshineRecognizer};
use sherpa_rs::sense_voice::{SenseVoiceConfig, SenseVoiceRecognizer};
use sherpa_rs::whisper::{WhisperConfig, WhisperRecognizer};
use sherpa_rs::zipformer::{ZipFormer, ZipFormerConfig};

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
                w_cfg.num_threads = Some(2);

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
        let raw_text = match recognizer {
            ActiveRecognizer::Whisper(w) => {
                let res = w.transcribe(sample_rate, samples);
                res.text
            }
            ActiveRecognizer::SenseVoice(sv) => {
                let res = sv.transcribe(sample_rate, samples);
                res.text
            }
            ActiveRecognizer::ZipFormer(zf) => {
                zf.decode(sample_rate, samples.to_vec())
            }
            ActiveRecognizer::Moonshine(ms) => {
                let res = ms.transcribe(sample_rate, samples);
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
