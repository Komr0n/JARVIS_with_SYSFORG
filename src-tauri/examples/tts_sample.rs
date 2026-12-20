use sysforge_lib::voice::tts::{TtsEngine, TtsSynthesizeRequest, TtsEngineType};
fn main() -> Result<(), String> {
    let mut engine = TtsEngine::new();
    engine.ensure_piper(std::path::Path::new("models/tts/vits-piper-ru_RU-dmitri-medium"))?;
    let result = engine.synthesize(&TtsSynthesizeRequest {
        text: "Привет, сэр. Все системы работают нормально.".into(),
        engine: Some(TtsEngineType::Piper), language: Some("ru".into()),
        speaker_id: None, speed: Some(1.0),
    })?;
    let wav = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &result.wav_base64)
        .map_err(|e| e.to_string())?;
    std::fs::write("tools/stt-bench/tts-check.wav", wav).map_err(|e| e.to_string())?;
    println!("{} {:.2}s", result.engine_used, result.duration_sec);
    Ok(())
}
