// src-tauri/src/voice/capture.rs
// Cross-platform native audio capture via CPAL with 16kHz mono resampling.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

#[derive(Clone, Default)]
pub struct AudioBuffer {
    samples: Arc<Mutex<Vec<f32>>>,
    is_capturing: Arc<AtomicBool>,
}

impl AudioBuffer {
    pub fn new() -> Self {
        Self {
            samples: Arc::new(Mutex::new(Vec::new())),
            is_capturing: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn append(&self, chunk: &[f32]) {
        if self.is_capturing.load(Ordering::Relaxed) {
            if let Ok(mut lock) = self.samples.lock() {
                lock.extend_from_slice(chunk);
            }
        }
    }

    pub fn take_all(&self) -> Vec<f32> {
        if let Ok(mut lock) = self.samples.lock() {
            let res = lock.clone();
            lock.clear();
            res
        } else {
            Vec::new()
        }
    }

    pub fn clear(&self) {
        if let Ok(mut lock) = self.samples.lock() {
            lock.clear();
        }
    }

    pub fn set_capturing(&self, capturing: bool) {
        self.is_capturing.store(capturing, Ordering::Relaxed);
    }

    pub fn is_capturing(&self) -> bool {
        self.is_capturing.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        self.samples.lock().map(|s| s.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
}

pub fn list_input_devices() -> Vec<AudioDeviceInfo> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.description().map(|desc| desc.name().to_string()).ok());
    let mut result = Vec::new();

    if let Ok(devices) = host.input_devices() {
        for device in devices {
            if let Ok(desc) = device.description() {
                let name = desc.name().to_string();
                let is_default = default_name.as_ref().map(|d| d == &name).unwrap_or(false);
                result.push(AudioDeviceInfo {
                    name,
                    is_default,
                });
            }
        }
    }
    result
}

pub struct AudioCapture {
    buffer: AudioBuffer,
    _stream: Option<Stream>,
}

impl AudioCapture {
    pub fn new() -> Self {
        Self {
            buffer: AudioBuffer::new(),
            _stream: None,
        }
    }

    pub fn buffer(&self) -> AudioBuffer {
        self.buffer.clone()
    }

    /// Start recording audio from default or specified input device. Resamples to 16 kHz mono.
    pub fn start(&mut self, device_name: Option<&str>) -> Result<(), String> {
        let host = cpal::default_host();
        let device = if let Some(target) = device_name {
            let mut found = None;
            if let Ok(devices) = host.input_devices() {
                for d in devices {
                    if let Ok(desc) = d.description() {
                        if desc.name() == target {
                            found = Some(d);
                            break;
                        }
                    }
                }
            }
            found.ok_or_else(|| format!("Audio device '{}' not found", target))?
        } else {
            host.default_input_device()
                .ok_or_else(|| "No default audio input device found.".to_string())?
        };

        let supported_config = device
            .default_input_config()
            .map_err(|e| format!("Failed to get default input config: {}", e))?;

        let sample_rate = supported_config.sample_rate();
        let channels = supported_config.channels() as usize;
        let sample_format = supported_config.sample_format();

        let buffer = self.buffer.clone();
        buffer.clear();
        buffer.set_capturing(true);

        let err_fn = |err| eprintln!("[VoiceCapture] Stream error: {}", err);

        let stream = match sample_format {
            SampleFormat::F32 => {
                let config = supported_config.into();
                device.build_input_stream(
                    config,
                    move |data: &[f32], _: &_| {
                        let mono = to_mono(data, channels);
                        let resampled = resample_linear(&mono, sample_rate, TARGET_SAMPLE_RATE);
                        buffer.append(&resampled);
                    },
                    err_fn,
                    None,
                )
            }
            SampleFormat::I16 => {
                let config = supported_config.into();
                device.build_input_stream(
                    config,
                    move |data: &[i16], _: &_| {
                        let f32_data: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                        let mono = to_mono(&f32_data, channels);
                        let resampled = resample_linear(&mono, sample_rate, TARGET_SAMPLE_RATE);
                        buffer.append(&resampled);
                    },
                    err_fn,
                    None,
                )
            }
            SampleFormat::U16 => {
                let config = supported_config.into();
                device.build_input_stream(
                    config,
                    move |data: &[u16], _: &_| {
                        let f32_data: Vec<f32> = data.iter().map(|&s| (s as f32 - 32768.0) / 32768.0).collect();
                        let mono = to_mono(&f32_data, channels);
                        let resampled = resample_linear(&mono, sample_rate, TARGET_SAMPLE_RATE);
                        buffer.append(&resampled);
                    },
                    err_fn,
                    None,
                )
            }
            _ => return Err(format!("Unsupported audio sample format: {:?}", sample_format)),
        }
        .map_err(|e| format!("Failed to build input audio stream: {}", e))?;

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream: {}", e))?;

        self._stream = Some(stream);
        Ok(())
    }

    /// Stop capturing and return collected 16kHz mono audio samples.
    pub fn stop(&mut self) -> Vec<f32> {
        self.buffer.set_capturing(false);
        self._stream = None;
        self.buffer.take_all()
    }
}

/// Convert multi-channel audio to mono by averaging channels.
fn to_mono(input: &[f32], channels: usize) -> Vec<f32> {
    if channels <= 1 {
        return input.to_vec();
    }
    input
        .chunks(channels)
        .map(|chunk| chunk.iter().sum::<f32>() / channels as f32)
        .collect()
}

/// Linear resampling to target sample rate (e.g., 44.1kHz / 48kHz -> 16kHz)
fn resample_linear(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if from_rate == to_rate || input.is_empty() {
        return input.to_vec();
    }

    let ratio = from_rate as f64 / to_rate as f64;
    let target_len = (input.len() as f64 / ratio).round() as usize;
    let mut output = Vec::with_capacity(target_len);

    for i in 0..target_len {
        let src_idx = i as f64 * ratio;
        let idx0 = src_idx.floor() as usize;
        let frac = (src_idx - idx0 as f64) as f32;

        if idx0 + 1 < input.len() {
            let s0 = input[idx0];
            let s1 = input[idx0 + 1];
            output.push(s0 + frac * (s1 - s0));
        } else if idx0 < input.len() {
            output.push(input[idx0]);
        }
    }

    output
}
