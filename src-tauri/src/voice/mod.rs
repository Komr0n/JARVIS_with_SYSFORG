pub mod capture;
pub mod engine;
pub mod hallucinations;
pub mod vad;

use capture::{list_input_devices, AudioCapture, AudioDeviceInfo};
pub use engine::{SttEngine, SttModelConfig, TranscriptionOutput};
use vad::VoiceActivityDetector;

use once_cell::sync::Lazy;
use std::path::PathBuf;
use std::sync::Mutex;

pub static CAPTURE_STATE: Lazy<Mutex<AudioCapture>> = Lazy::new(|| Mutex::new(AudioCapture::new()));
pub static VAD_STATE: Lazy<Mutex<Option<VoiceActivityDetector>>> = Lazy::new(|| Mutex::new(None));
pub static STT_STATE: Lazy<Mutex<SttEngine>> = Lazy::new(|| Mutex::new(SttEngine::default()));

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
            // Read without clearing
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
    stt.transcribe(16_000, &samples)
        .map_err(|e| e.to_string())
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
    if let Ok(mut vad_guard) = VAD_STATE.lock() {
        if let Some(vad) = vad_guard.as_mut() {
            return vad.process_chunk(&chunk);
        }
    }
    (false, false, false)
}

#[tauri::command]
pub fn voice_clean_transcript(text: String) -> String {
    hallucinations::clean_transcript(&text).unwrap_or_default()
}
