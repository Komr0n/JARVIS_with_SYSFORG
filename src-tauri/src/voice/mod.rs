// src-tauri/src/voice/mod.rs
pub mod barge_in;
pub mod capture;
pub mod clone_sidecar;
pub mod engine;
pub mod hallucinations;
pub mod player;
pub mod tts;
pub mod vad;

use capture::{list_input_devices, AudioCapture, AudioDeviceInfo};
pub use engine::{SttEngine, SttModelConfig, TranscriptionOutput};
use vad::VoiceActivityDetector;

pub use barge_in::{BargeInDetector, BargeInMetrics};
pub use clone_sidecar::{
    SidecarHardwareInfo, VoiceCloneComparison, VoiceCloneSidecarManager, VoiceEnrollmentResult,
};
pub use player::AudioPlayer;
pub use tts::{TtsAudioResult, TtsEngine, TtsEngineType, TtsSynthesizeRequest};

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Mutex;

pub static CAPTURE_STATE: Lazy<Mutex<AudioCapture>> = Lazy::new(|| Mutex::new(AudioCapture::new()));
pub static VAD_STATE: Lazy<Mutex<Option<VoiceActivityDetector>>> = Lazy::new(|| Mutex::new(None));
pub static STT_STATE: Lazy<Mutex<SttEngine>> = Lazy::new(|| Mutex::new(SttEngine::default()));

pub static TTS_ENGINE: Lazy<Mutex<TtsEngine>> = Lazy::new(|| Mutex::new(TtsEngine::new()));
pub static AUDIO_PLAYER: Lazy<AudioPlayer> = Lazy::new(AudioPlayer::new);
pub static VOICE_CLONE_MGR: Lazy<VoiceCloneSidecarManager> = Lazy::new(VoiceCloneSidecarManager::new);
pub static BARGE_IN_DETECTOR: Lazy<BargeInDetector> =
    Lazy::new(|| BargeInDetector::new(AUDIO_PLAYER.clone()));

#[derive(Serialize, Deserialize)]
pub struct BargeInStats {
    pub enabled: bool,
    pub is_speaking: bool,
    pub barge_in_count: u64,
    pub sample_rate_hz: u32,
    pub last_frame_samples: usize,
    pub speech_frames_threshold: u64,
    pub min_confirmation_window_ms: f64,
    pub last_onset_to_trigger_ms: Option<f64>,
    pub min_onset_to_trigger_ms: Option<f64>,
    pub max_onset_to_trigger_ms: Option<f64>,
    pub last_stop_latency_ms: Option<f64>,
    pub min_stop_latency_ms: Option<f64>,
    pub max_stop_latency_ms: Option<f64>,
    pub avg_stop_latency_ms: Option<f64>,
    pub echo_reject_count: u64,
    pub energy_gate_reject_count: u64,
    pub aec_available: bool,
    pub aec_status: String,
    pub echo_gate_rms: f32,
}

// ---------------- STT Commands ----------------

#[tauri::command]
pub fn voice_check_availability() -> bool {
    true
}

#[tauri::command]
pub fn voice_list_devices() -> Vec<AudioDeviceInfo> {
    list_input_devices()
}

#[tauri::command]
pub fn voice_start_capture(device_name: Option<String>) -> Result<(), String> {
    let mut capture = CAPTURE_STATE
        .lock()
        .map_err(|_| "Failed to acquire audio capture lock".to_string())?;
    capture.start(device_name.as_deref())
}

#[tauri::command]
pub fn voice_stop_capture() -> Result<Vec<f32>, String> {
    let mut capture = CAPTURE_STATE
        .lock()
        .map_err(|_| "Failed to acquire audio capture lock".to_string())?;
    Ok(capture.stop())
}

#[tauri::command]
pub fn voice_get_captured_samples(clear: bool) -> Vec<f32> {
    if let Ok(capture) = CAPTURE_STATE.lock() {
        let buffer = capture.buffer();
        if clear {
            buffer.take_all()
        } else {
            let samples = buffer.take_all();
            for chunk in samples.chunks(1024) {
                buffer.append(chunk);
            }
            samples
        }
    } else {
        Vec::new()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalSttModelPaths {
    pub encoder_path: String,
    pub decoder_path: String,
    pub tokens_path: String,
    pub model_name: String,
    #[serde(default)]
    pub model_type: Option<String>,
    #[serde(default)]
    pub model_path: Option<String>,
}

#[tauri::command]
pub fn voice_find_giga_model() -> Option<LocalSttModelPaths> {
    let mut roots = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("models/stt/gigaam"));
        if let Some(parent) = cwd.parent() { roots.push(parent.join("models/stt/gigaam")); }
    }
    if let Some(data) = dirs::data_dir() { roots.push(data.join("sysforge/models/stt/gigaam")); }
    for root in roots {
        for entry in walkdir::WalkDir::new(root).max_depth(3).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_dir() { continue; }
            let files: Vec<PathBuf> = match std::fs::read_dir(entry.path()) {
                Ok(it) => it.flatten().map(|e| e.path()).collect(),
                Err(_) => continue,
            };
            let model = files.iter().find(|p| p.file_name().and_then(|s| s.to_str()).map(|s| s == "model.int8.onnx" || s == "model.onnx").unwrap_or(false));
            let tokens = files.iter().find(|p| p.file_name().and_then(|s| s.to_str()) == Some("tokens.txt"));
            if let (Some(model), Some(tokens)) = (model, tokens) {
                return Some(LocalSttModelPaths {
                    encoder_path: String::new(), decoder_path: String::new(),
                    tokens_path: tokens.to_string_lossy().into_owned(),
                    model_name: "GigaAM Russian".into(), model_type: Some("GigaAM".into()),
                    model_path: Some(model.to_string_lossy().into_owned()),
                });
            }
        }
    }
    None
}

fn find_whisper_files_in_dir(dir: &std::path::Path) -> Option<LocalSttModelPaths> {
    if !dir.is_dir() {
        return None;
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .collect();

    // Find tokens file
    let tokens = entries.iter().find(|p| {
        p.file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.to_lowercase().ends_with("tokens.txt"))
            .unwrap_or(false)
    })?;

    // Prefer quantized weights for faster local inference and lower memory use.
    let pick_onnx = |kind: &str| -> Option<PathBuf> {
        let matches: Vec<&PathBuf> = entries
            .iter()
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| {
                        let l = n.to_lowercase();
                        l.ends_with(".onnx") && l.contains(kind)
                    })
                    .unwrap_or(false)
            })
            .collect();
        matches
            .iter()
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    .contains(".int8.")
            })
            .or_else(|| matches.first())
            .map(|p| (*p).clone())
    };

    let encoder = pick_onnx("encoder")?;
    let decoder = pick_onnx("decoder")?;
    let dir_name = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("whisper")
        .to_string();

    // Skip English-only models if looking for multilingual STT
    if dir_name.to_lowercase().ends_with(".en") {
        return None;
    }

    Some(LocalSttModelPaths {
        model_type: None,
        model_path: None,
        encoder_path: encoder.to_string_lossy().to_string(),
        decoder_path: decoder.to_string_lossy().to_string(),
        tokens_path: tokens.to_string_lossy().to_string(),
        model_name: dir_name,
    })
}

fn scan_stt_models_recursive(root: &std::path::Path, max_depth: usize) -> Option<LocalSttModelPaths> {
    if !root.is_dir() {
        return None;
    }
    if let Some(found) = find_whisper_files_in_dir(root) {
        return Some(found);
    }
    if max_depth == 0 {
        return None;
    }
    let mut subdirs: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    // Prefer larger/better models when multiple exist (medium > small > base > tiny)
    subdirs.sort_by(|a, b| {
        let rank = |p: &PathBuf| {
            let s = p.to_string_lossy().to_lowercase();
            if s.contains("large") || s.contains("turbo") { 0 }
            else if s.contains("medium") { 1 }
            else if s.contains("small") { 2 }
            else if s.contains("base") { 3 }
            else if s.contains("tiny") { 4 }
            else { 5 }
        };
        rank(a).cmp(&rank(b))
    });
    for sub in subdirs {
        if let Some(found) = scan_stt_models_recursive(&sub, max_depth - 1) {
            return Some(found);
        }
    }
    None
}

#[tauri::command]
pub fn voice_find_local_stt_model() -> Option<LocalSttModelPaths> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd.join("models").join("stt"));
        if let Some(parent) = cwd.parent() {
            roots.push(parent.join("models").join("stt"));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent();
        for _ in 0..4 {
            if let Some(dir) = cur {
                roots.push(dir.join("models").join("stt"));
                cur = dir.parent();
            } else {
                break;
            }
        }
    }
    if let Some(data) = dirs::data_dir() {
        roots.push(data.join("sysforge").join("models").join("stt"));
    }

    for root in roots {
        if let Some(found) = scan_stt_models_recursive(&root, 4) {
            return Some(found);
        }
    }
    None
}

#[tauri::command]
pub async fn voice_load_model(config: SttModelConfig) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        let mut stt = STT_STATE
            .lock()
            .map_err(|_| "Failed to acquire STT lock".to_string())?;
        stt.load_model(config).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("STT load task failed: {}", e))?
}

#[tauri::command]
pub fn voice_unload_model() -> Result<(), String> {
    let mut stt = STT_STATE
        .lock()
        .map_err(|_| "Failed to acquire STT lock".to_string())?;
    stt.unload();
    Ok(())
}

#[tauri::command]
pub fn voice_is_model_loaded() -> bool {
    if let Ok(stt) = STT_STATE.lock() {
        stt.is_loaded()
    } else {
        false
    }
}

#[tauri::command]
pub async fn voice_transcribe(samples: Vec<f32>) -> Result<TranscriptionOutput, String> {
    tokio::task::spawn_blocking(move || {
        let mut stt = STT_STATE
            .lock()
            .map_err(|_| "Failed to acquire STT lock".to_string())?;
        stt.transcribe(16_000, &samples).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("STT transcribe task failed: {}", e))?
}

#[tauri::command]
pub fn voice_init_vad(model_path: String) -> Result<(), String> {
    let mut vad_guard = VAD_STATE
        .lock()
        .map_err(|_| "Failed to acquire VAD lock".to_string())?;
    let path = PathBuf::from(model_path);
    let detector = VoiceActivityDetector::new(&path)?;
    *vad_guard = Some(detector);
    Ok(())
}

#[tauri::command]
pub fn voice_vad_process_chunk(chunk: Vec<f32>) -> (bool, bool, bool) {
    let vad_result = if let Ok(mut vad_guard) = VAD_STATE.lock() {
        vad_guard.as_mut().map(|vad| vad.process_chunk(&chunk))
    } else {
        None
    };
    if let Some(res) = vad_result {
        BARGE_IN_DETECTOR.process_mic_chunk_with_vad_state(&chunk, Some(res.0));
        return res;
    }
    BARGE_IN_DETECTOR.process_mic_chunk_with_vad_state(&chunk, None);
    (false, false, false)
}

#[tauri::command]
pub fn voice_clean_transcript(text: String) -> String {
    hallucinations::clean_transcript(&text).unwrap_or_default()
}

// ---------------- TTS & Playback Commands ----------------

#[tauri::command]
pub async fn voice_tts_synthesize(app: tauri::AppHandle, request: TtsSynthesizeRequest) -> Result<TtsAudioResult, String> {
    use tauri::Manager;
    let bundled = app.path().resource_dir().ok().map(|p| p.join("tts-piper"));
    tokio::task::spawn_blocking(move || {
    let mut engine = TTS_ENGINE
        .lock()
        .map_err(|e| format!("Failed to lock TTS engine: {}", e))?;
    let root = bundled.filter(|p| p.join("ru_RU-dmitri-medium.onnx").is_file())
        .unwrap_or_else(|| std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../models/tts/vits-piper-ru_RU-dmitri-medium"));
    engine.ensure_piper(&root)?;
    let result = engine.synthesize(&request)?;
    if result.engine_used == "synthetic-preview" {
        return Err("Русская модель озвучивания недоступна".into());
    }
    Ok(result)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn voice_tts_play(samples: Vec<f32>, sample_rate: Option<u32>) -> Result<(), String> {
    let rate = sample_rate.unwrap_or(22_050);
    AUDIO_PLAYER.play_samples(samples, rate)
}

#[tauri::command]
pub fn voice_tts_play_wav(wav_base64: String) -> Result<(), String> {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    use hound::WavReader;

    let bytes = STANDARD
        .decode(&wav_base64)
        .map_err(|e| format!("Invalid Base64 WAV: {}", e))?;

    let mut reader = WavReader::new(Cursor::new(bytes))
        .map_err(|e| format!("Invalid WAV format: {}", e))?;
    let spec = reader.spec();

    let samples: Result<Vec<f32>, String> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let max_val = (1i32 << (spec.bits_per_sample - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| (v as f32) / max_val).map_err(|e| e.to_string()))
                .collect()
        }
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .map(|s| s.map_err(|e| e.to_string()))
            .collect(),
    };

    let pcm = samples?;
    AUDIO_PLAYER.play_samples(pcm, spec.sample_rate)
}

#[tauri::command]
pub fn voice_tts_stop() -> Result<(), String> {
    AUDIO_PLAYER.stop();
    Ok(())
}

#[tauri::command]
pub fn voice_tts_is_speaking() -> bool {
    AUDIO_PLAYER.is_speaking()
}

// ---------------- Barge-In Commands ----------------

#[tauri::command]
pub fn voice_barge_in_check(chunk: Vec<f32>) -> Result<bool, String> {
    let vad_speech = if let Ok(mut vad_guard) = VAD_STATE.lock() {
        vad_guard.as_mut().map(|vad| vad.process_chunk(&chunk).0)
    } else {
        None
    };
    Ok(BARGE_IN_DETECTOR.process_mic_chunk_with_vad_state(&chunk, vad_speech))
}

#[tauri::command]
pub fn voice_barge_in_set_enabled(enabled: bool) -> Result<(), String> {
    BARGE_IN_DETECTOR.set_enabled(enabled);
    Ok(())
}

#[tauri::command]
pub fn voice_barge_in_get_stats() -> Result<BargeInStats, String> {
    let m = BARGE_IN_DETECTOR.get_metrics();
    Ok(BargeInStats {
        enabled: m.enabled,
        is_speaking: m.is_speaking,
        barge_in_count: m.barge_in_count,
        sample_rate_hz: m.sample_rate_hz,
        last_frame_samples: m.last_frame_samples,
        speech_frames_threshold: m.speech_frames_threshold,
        min_confirmation_window_ms: m.min_confirmation_window_ms,
        last_onset_to_trigger_ms: m.last_onset_to_trigger_ms,
        min_onset_to_trigger_ms: m.min_onset_to_trigger_ms,
        max_onset_to_trigger_ms: m.max_onset_to_trigger_ms,
        last_stop_latency_ms: m.last_stop_latency_ms,
        min_stop_latency_ms: m.min_stop_latency_ms,
        max_stop_latency_ms: m.max_stop_latency_ms,
        avg_stop_latency_ms: m.avg_stop_latency_ms,
        echo_reject_count: m.echo_reject_count,
        energy_gate_reject_count: m.energy_gate_reject_count,
        aec_available: m.aec_available,
        aec_status: m.aec_status,
        echo_gate_rms: m.echo_gate_rms,
    })
}

#[tauri::command]
pub fn voice_barge_in_configure(speech_frames_threshold: u64, echo_gate_rms: f32) -> Result<(), String> {
    BARGE_IN_DETECTOR.configure(speech_frames_threshold, echo_gate_rms);
    Ok(())
}

#[tauri::command]
pub fn voice_barge_in_reset_stats() -> Result<(), String> {
    BARGE_IN_DETECTOR.reset_stats();
    Ok(())
}

// ---------------- Voice Cloning Sidecar Commands ----------------

#[tauri::command]
pub fn voice_clone_compare_backends() -> Result<VoiceCloneComparison, String> {
    VOICE_CLONE_MGR.compare_backends()
}

#[tauri::command]
pub fn voice_clone_enroll(audio_path: String, consent_given: bool) -> Result<VoiceEnrollmentResult, String> {
    VOICE_CLONE_MGR.enroll_voice(&audio_path, consent_given)
}

#[tauri::command]
pub fn voice_clone_synthesize(
    text: String,
    language: String,
    backend: Option<String>,
    speed: Option<f32>,
) -> Result<TtsAudioResult, String> {
    let chosen_backend = backend.unwrap_or_else(|| "f5-tts".to_string());
    let ref_profile = dirs::home_dir()
        .map(|h| h.join(".jarvis").join("voice_profiles").join("owner_reference.wav"))
        .unwrap_or_default()
        .to_string_lossy()
        .to_string();

    let clone_res = VOICE_CLONE_MGR.synthesize_clone(
        &text,
        &ref_profile,
        &language,
        &chosen_backend,
        speed.unwrap_or(1.0),
    )?;

    if clone_res.status != "ok" {
        return Err(clone_res.message.unwrap_or_else(|| "Voice clone synthesis failed".to_string()));
    }

    let audio_path = clone_res
        .audio_path
        .ok_or_else(|| "No audio path returned from voice cloning sidecar".to_string())?;

    // Read generated WAV bytes and return as standard TtsAudioResult
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    let wav_bytes = std::fs::read(&audio_path)
        .map_err(|e| format!("Failed to read cloned WAV file: {}", e))?;
    let wav_base64 = STANDARD.encode(&wav_bytes);

    Ok(TtsAudioResult {
        samples: Vec::new(),
        sample_rate: clone_res.sample_rate.unwrap_or(24_000),
        duration_sec: clone_res.duration_sec.unwrap_or(1.5),
        wav_base64,
        engine_used: format!("clone-{}", chosen_backend),
        language,
    })
}

#[tauri::command]
pub fn voice_clone_sidecar_status() -> Result<SidecarHardwareInfo, String> {
    VOICE_CLONE_MGR.ping()
}

#[tauri::command]
pub fn voice_clone_sidecar_shutdown() -> Result<(), String> {
    VOICE_CLONE_MGR.shutdown()
}
