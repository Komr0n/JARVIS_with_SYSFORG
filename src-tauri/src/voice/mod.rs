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

pub use barge_in::BargeInDetector;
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

#[tauri::command]
pub fn voice_load_model(config: SttModelConfig) -> Result<(), String> {
    let mut stt = STT_STATE
        .lock()
        .map_err(|_| "Failed to acquire STT lock".to_string())?;
    stt.load_model(config).map_err(|e| e.to_string())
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
pub fn voice_transcribe(samples: Vec<f32>) -> Result<TranscriptionOutput, String> {
    let mut stt = STT_STATE
        .lock()
        .map_err(|_| "Failed to acquire STT lock".to_string())?;
    stt.transcribe(16_000, &samples).map_err(|e| e.to_string())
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
    let is_speech = if let Ok(mut vad_guard) = VAD_STATE.lock() {
        if let Some(vad) = vad_guard.as_mut() {
            let res = vad.process_chunk(&chunk);
            // Check barge-in automatically
            BARGE_IN_DETECTOR.process_mic_chunk(&chunk, res.0);
            return res;
        }
        false
    } else {
        false
    };
    BARGE_IN_DETECTOR.process_mic_chunk(&chunk, is_speech);
    (false, false, false)
}

#[tauri::command]
pub fn voice_clean_transcript(text: String) -> String {
    hallucinations::clean_transcript(&text).unwrap_or_default()
}

// ---------------- TTS & Playback Commands ----------------

#[tauri::command]
pub fn voice_tts_synthesize(request: TtsSynthesizeRequest) -> Result<TtsAudioResult, String> {
    let engine = TTS_ENGINE
        .lock()
        .map_err(|e| format!("Failed to lock TTS engine: {}", e))?;
    engine.synthesize(&request)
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
        if let Some(vad) = vad_guard.as_mut() {
            vad.process_chunk(&chunk).0
        } else {
            false
        }
    } else {
        false
    };
    Ok(BARGE_IN_DETECTOR.process_mic_chunk(&chunk, vad_speech))
}

#[tauri::command]
pub fn voice_barge_in_set_enabled(enabled: bool) -> Result<(), String> {
    BARGE_IN_DETECTOR.set_enabled(enabled);
    Ok(())
}

#[tauri::command]
pub fn voice_barge_in_get_stats() -> Result<BargeInStats, String> {
    Ok(BargeInStats {
        enabled: BARGE_IN_DETECTOR.is_enabled(),
        is_speaking: AUDIO_PLAYER.is_speaking(),
        barge_in_count: BARGE_IN_DETECTOR.get_barge_in_count(),
    })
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
