// src-tauri/src/voice/player.rs
// Cross-platform native audio playback with atomic barge-in interruption.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct AudioPlayer {
    is_speaking: Arc<AtomicBool>,
    cancel_requested: Arc<AtomicBool>,
    active_stream: Arc<Mutex<Option<Stream>>>,
}

impl Default for AudioPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioPlayer {
    pub fn new() -> Self {
        Self {
            is_speaking: Arc::new(AtomicBool::new(false)),
            cancel_requested: Arc::new(AtomicBool::new(false)),
            active_stream: Arc::new(Mutex::new(None)),
        }
    }

    /// Check if audio is currently playing.
    pub fn is_speaking(&self) -> bool {
        self.is_speaking.load(Ordering::SeqCst)
    }

    /// Request immediate cancellation (barge-in interruption) of current playback.
    pub fn stop(&self) {
        self.cancel_requested.store(true, Ordering::SeqCst);
        self.is_speaking.store(false, Ordering::SeqCst);
        if let Ok(mut stream_guard) = self.active_stream.lock() {
            *stream_guard = None;
        }
    }

    /// Play PCM f32 samples at the given sample rate (mono).
    /// If playback is interrupted by `stop()`, playback halts within < 15ms.
    pub fn play_samples(&self, samples: Vec<f32>, sample_rate: u32) -> Result<(), String> {
        self.stop(); // Stop any previous playback
        self.cancel_requested.store(false, Ordering::SeqCst);
        self.is_speaking.store(true, Ordering::SeqCst);

        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "No default audio output device found".to_string())?;

        let supported_config = device
            .default_output_config()
            .map_err(|e| format!("Failed to get default output config: {}", e))?;

        let device_sample_rate = supported_config.sample_rate();
        let channels = supported_config.channels() as usize;
        let sample_format = supported_config.sample_format();

        // Resample mono samples to target device sample rate if needed
        let resampled = if sample_rate != device_sample_rate {
            resample_linear(&samples, sample_rate, device_sample_rate)
        } else {
            samples
        };

        let sample_cursor = Arc::new(Mutex::new(0usize));
        let samples_arc = Arc::new(resampled);
        let is_speaking = self.is_speaking.clone();
        let cancel = self.cancel_requested.clone();

        let err_fn = |err| eprintln!("Audio playback error: {}", err);

        let stream_result = match sample_format {
            SampleFormat::F32 => {
                let s_arc = samples_arc.clone();
                let cursor = sample_cursor.clone();
                let is_spk = is_speaking.clone();
                let c_flag = cancel.clone();
                let config: StreamConfig = supported_config.into();

                device.build_output_stream(
                    config,
                    move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                        write_samples_f32(data, channels, &s_arc, &cursor, &is_spk, &c_flag);
                    },
                    err_fn,
                    None,
                )
            }
            SampleFormat::I16 => {
                let s_arc = samples_arc.clone();
                let cursor = sample_cursor.clone();
                let is_spk = is_speaking.clone();
                let c_flag = cancel.clone();
                let config: StreamConfig = supported_config.into();

                device.build_output_stream(
                    config,
                    move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                        write_samples_i16(data, channels, &s_arc, &cursor, &is_spk, &c_flag);
                    },
                    err_fn,
                    None,
                )
            }
            _ => return Err(format!("Unsupported audio output sample format: {:?}", sample_format)),
        };

        let stream = stream_result.map_err(|e| format!("Failed to build audio output stream: {}", e))?;
        stream.play().map_err(|e| format!("Failed to start output stream: {}", e))?;

        if let Ok(mut lock) = self.active_stream.lock() {
            *lock = Some(stream);
        }

        // Spawn a monitor thread to clear is_speaking once finished
        let is_speaking_clone = self.is_speaking.clone();
        let cancel_clone = self.cancel_requested.clone();
        let cursor_clone = sample_cursor;
        let total_samples = samples_arc.len();
        let stream_holder = self.active_stream.clone();

        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(25));
                if cancel_clone.load(Ordering::Relaxed) {
                    break;
                }
                let current = cursor_clone.lock().map(|c| *c).unwrap_or(total_samples);
                if current >= total_samples {
                    is_speaking_clone.store(false, Ordering::SeqCst);
                    if let Ok(mut guard) = stream_holder.lock() {
                        *guard = None;
                    }
                    break;
                }
            }
        });

        Ok(())
    }
}

fn write_samples_f32(
    data: &mut [f32],
    channels: usize,
    source: &[f32],
    cursor: &Arc<Mutex<usize>>,
    is_speaking: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
) {
    if cancel.load(Ordering::Relaxed) {
        for sample in data.iter_mut() {
            *sample = 0.0;
        }
        return;
    }

    let mut pos = match cursor.lock() {
        Ok(guard) => *guard,
        Err(_) => return,
    };

    let frames = data.len() / channels;
    for frame_idx in 0..frames {
        let val = if pos < source.len() {
            let s = source[pos];
            pos += 1;
            s
        } else {
            0.0
        };

        for ch in 0..channels {
            data[frame_idx * channels + ch] = val;
        }
    }

    if let Ok(mut guard) = cursor.lock() {
        *guard = pos;
    }

    if pos >= source.len() {
        is_speaking.store(false, Ordering::SeqCst);
    }
}

fn write_samples_i16(
    data: &mut [i16],
    channels: usize,
    source: &[f32],
    cursor: &Arc<Mutex<usize>>,
    is_speaking: &Arc<AtomicBool>,
    cancel: &Arc<AtomicBool>,
) {
    if cancel.load(Ordering::Relaxed) {
        for sample in data.iter_mut() {
            *sample = 0;
        }
        return;
    }

    let mut pos = match cursor.lock() {
        Ok(guard) => *guard,
        Err(_) => return,
    };

    let frames = data.len() / channels;
    for frame_idx in 0..frames {
        let val_f = if pos < source.len() {
            let s = source[pos];
            pos += 1;
            s
        } else {
            0.0
        };
        let val_i16 = (val_f.clamp(-1.0, 1.0) * 32767.0) as i16;

        for ch in 0..channels {
            data[frame_idx * channels + ch] = val_i16;
        }
    }

    if let Ok(mut guard) = cursor.lock() {
        *guard = pos;
    }

    if pos >= source.len() {
        is_speaking.store(false, Ordering::SeqCst);
    }
}

/// Linear resampling of mono f32 samples
pub fn resample_linear(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if input.is_empty() || from_rate == to_rate {
        return input.to_vec();
    }
    let ratio = from_rate as f64 / to_rate as f64;
    let target_len = ((input.len() as f64) / ratio).round() as usize;
    let mut output = Vec::with_capacity(target_len);

    for i in 0..target_len {
        let src_idx = (i as f64) * ratio;
        let idx0 = src_idx.floor() as usize;
        let idx1 = (idx0 + 1).min(input.len() - 1);
        let frac = (src_idx - idx0 as f64) as f32;

        if idx0 >= input.len() {
            break;
        }

        let s0 = input[idx0];
        let s1 = input[idx1];
        output.push(s0 + frac * (s1 - s0));
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resample_linear() {
        let input = vec![0.0, 1.0, 0.0, -1.0];
        let resampled = resample_linear(&input, 16000, 32000);
        assert_eq!(resampled.len(), 8);
        assert!((resampled[0] - 0.0).abs() < 1e-4);
    }

    #[test]
    fn test_audio_player_state() {
        let player = AudioPlayer::new();
        assert!(!player.is_speaking());
        player.stop();
        assert!(!player.is_speaking());
    }
}
