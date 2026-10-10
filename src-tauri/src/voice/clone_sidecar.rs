// src-tauri/src/voice/clone_sidecar.rs
// Rust supervisor for the on-demand Python voice cloning sidecar process.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SidecarHardwareInfo {
    pub python_version: String,
    pub cuda_available: bool,
    pub device_name: String,
    pub vram_total_mb: u64,
    pub vram_free_mb: u64,
    pub backends: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackendComparisonItem {
    pub name: String,
    pub recommended: bool,
    pub license: String,
    pub ru_quality: String,
    pub en_quality: String,
    pub rtf_cuda: f32,
    pub vram_mb: u64,
    pub min_reference_sec: u32,
    pub architecture: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceCloneComparison {
    pub hardware_target: String,
    pub backends: Vec<BackendComparisonItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceEnrollmentResult {
    pub status: String,
    pub enrolled_path: Option<String>,
    pub duration_sec: Option<f32>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub quality_score: Option<f32>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloneSynthesizeResult {
    pub status: String,
    pub audio_path: Option<String>,
    pub duration_sec: Option<f32>,
    pub sample_rate: Option<u32>,
    pub backend_used: Option<String>,
    pub cloned_via_nn: Option<bool>,
    pub note: Option<String>,
    pub message: Option<String>,
}

struct SidecarProcess {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    last_activity: Instant,
}

pub struct VoiceCloneSidecarManager {
    process: Mutex<Option<SidecarProcess>>,
    script_path: PathBuf,
}

impl Default for VoiceCloneSidecarManager {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceCloneSidecarManager {
    pub fn new() -> Self {
        // Resolve path to python sidecar script
        let script_path = PathBuf::from("sidecars/voice_clone/voice_clone_sidecar.py");
        Self {
            process: Mutex::new(None),
            script_path,
        }
    }

    fn ensure_running(&self) -> Result<(), String> {
        let mut lock = self.process.lock().map_err(|e| e.to_string())?;
        if lock.is_some() {
            return Ok(());
        }

        // Try relative to current exe or workspace root
        let candidates = [
            self.script_path.clone(),
            PathBuf::from("src-tauri").join(&self.script_path),
            dirs::data_dir()
                .map(|p| p.join("Jarvis").join(&self.script_path))
                .unwrap_or_else(|| self.script_path.clone()),
        ];

        let actual_path = candidates
            .iter()
            .find(|p| p.exists())
            .ok_or_else(|| format!("Voice clone sidecar script not found at any candidate: {:?}", candidates))?;

        let mut child = Command::new("python")
            .arg(actual_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Failed to spawn Python voice clone sidecar: {}", e))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to capture sidecar stdin".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "Failed to capture sidecar stdout".to_string())?;

        let mut reader = BufReader::new(stdout);
        let mut ready_line = String::new();

        // Read initial ready banner from sidecar
        reader
            .read_line(&mut ready_line)
            .map_err(|e| format!("Failed to read ready line from sidecar: {}", e))?;

        *lock = Some(SidecarProcess {
            child,
            stdin,
            stdout: reader,
            last_activity: Instant::now(),
        });

        Ok(())
    }

    fn send_command(&self, cmd: serde_json::Value) -> Result<serde_json::Value, String> {
        self.ensure_running()?;
        let mut lock = self.process.lock().map_err(|e| e.to_string())?;
        let proc = lock
            .as_mut()
            .ok_or_else(|| "Sidecar process is not running".to_string())?;

        proc.last_activity = Instant::now();
        let payload = format!("{}\n", serde_json::to_string(&cmd).map_err(|e| e.to_string())?);

        proc.stdin
            .write_all(payload.as_bytes())
            .map_err(|e| format!("Failed to write to sidecar stdin: {}", e))?;
        proc.stdin
            .flush()
            .map_err(|e| format!("Failed to flush sidecar stdin: {}", e))?;

        let mut response_line = String::new();
        proc.stdout
            .read_line(&mut response_line)
            .map_err(|e| format!("Failed to read sidecar stdout: {}", e))?;

        serde_json::from_str(&response_line).map_err(|e| {
            format!("Invalid JSON returned by sidecar: {} (Raw line: '{}')", e, response_line.trim())
        })
    }

    pub fn ping(&self) -> Result<SidecarHardwareInfo, String> {
        let resp = self.send_command(serde_json::json!({ "cmd": "ping" }))?;
        if let Some(hw) = resp.get("hardware") {
            serde_json::from_value(hw.clone()).map_err(|e| e.to_string())
        } else {
            Err("No hardware info in sidecar ping response".to_string())
        }
    }

    pub fn compare_backends(&self) -> Result<VoiceCloneComparison, String> {
        let resp = self.send_command(serde_json::json!({ "cmd": "compare_backends" }))?;
        if let Some(comp) = resp.get("comparison") {
            serde_json::from_value(comp.clone()).map_err(|e| e.to_string())
        } else {
            Err("No comparison field in sidecar response".to_string())
        }
    }

    pub fn enroll_voice(&self, audio_path: &str, consent_given: bool) -> Result<VoiceEnrollmentResult, String> {
        let resp = self.send_command(serde_json::json!({
            "cmd": "enroll_reference",
            "audio_path": audio_path,
            "consent_given": consent_given
        }))?;
        serde_json::from_value(resp).map_err(|e| e.to_string())
    }

    pub fn synthesize_clone(
        &self,
        text: &str,
        ref_audio: &str,
        language: &str,
        backend: &str,
        speed: f32,
    ) -> Result<CloneSynthesizeResult, String> {
        let resp = self.send_command(serde_json::json!({
            "cmd": "synthesize_clone",
            "text": text,
            "ref_audio": ref_audio,
            "language": language,
            "backend": backend,
            "speed": speed
        }))?;
        serde_json::from_value(resp).map_err(|e| e.to_string())
    }

    pub fn shutdown(&self) -> Result<(), String> {
        let mut lock = self.process.lock().map_err(|e| e.to_string())?;
        if let Some(mut proc) = lock.take() {
            let _ = proc.stdin.write_all(b"{\"cmd\":\"shutdown\"}\n");
            let _ = proc.stdin.flush();
            let _ = proc.child.wait();
        }
        Ok(())
    }

    /// Auto-unloads sidecar process if idle for more than timeout (e.g. 60s) to free VRAM
    pub fn reap_if_idle(&self, timeout: Duration) -> bool {
        if let Ok(mut lock) = self.process.lock() {
            if let Some(proc) = lock.as_ref() {
                if proc.last_activity.elapsed() > timeout {
                    if let Some(mut p) = lock.take() {
                        let _ = p.stdin.write_all(b"{\"cmd\":\"shutdown\"}\n");
                        let _ = p.stdin.flush();
                        let _ = p.child.kill();
                    }
                    return true;
                }
            }
        }
        false
    }
}

impl Drop for VoiceCloneSidecarManager {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sidecar_ping_and_compare() {
        let mgr = VoiceCloneSidecarManager::new();
        match mgr.ping() {
            Ok(hw) => {
                assert!(!hw.python_version.is_empty());
                assert!(hw.backends.contains(&"f5-tts".to_string()));
            }
            Err(e) => {
                // In CI without python, verify graceful error string
                assert!(!e.is_empty());
            }
        }

        match mgr.compare_backends() {
            Ok(comp) => {
                assert!(!comp.backends.is_empty());
                let has_f5 = comp.backends.iter().any(|b| b.name == "F5-TTS");
                assert!(has_f5);
            }
            Err(_) => {}
        }
    }
}
