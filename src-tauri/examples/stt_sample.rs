use sysforge_lib::voice::{SttEngine, SttModelConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::args().nth(1).ok_or("missing model directory")?;
    let wav = std::env::args().nth(2).ok_or("missing WAV path")?;
    let language = std::env::args().nth(3).unwrap_or_else(|| "ru".into());
    let root = std::path::PathBuf::from(root);
    let mut engine = SttEngine::default();
    let config = if root.join("model.int8.onnx").exists() {
        SttModelConfig::GigaAM { model: root.join("model.int8.onnx"), tokens: root.join("tokens.txt") }
    } else {
        SttModelConfig::Whisper {
        encoder: root.join("base-encoder.int8.onnx"),
        decoder: root.join("base-decoder.int8.onnx"),
        tokens: root.join("base-tokens.txt"),
        language,
        }
    };
    engine.load_model(config)?;
    let mut reader = hound::WavReader::open(wav)?;
    let spec = reader.spec();
    if spec.sample_rate != 16000 || spec.channels != 1 {
        return Err("expected 16 kHz mono WAV".into());
    }
    let samples = if spec.sample_format == hound::SampleFormat::Float {
        reader.samples::<f32>().collect::<Result<Vec<_>, _>>()?
    } else {
        reader.samples::<i16>().map(|s| s.map(|v| v as f32 / 32768.0)).collect::<Result<Vec<_>, _>>()?
    };
    let result = engine.transcribe(spec.sample_rate, &samples)?;
    println!("text={} hallucination={} latency_ms={}", result.clean_text, result.is_hallucination, result.latency_ms);
    Ok(())
}
