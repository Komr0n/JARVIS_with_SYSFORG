use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Indicates which subsystem currently claims priority in GPU VRAM (4 GB budget).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VramOwner {
    Idle,
    SpeechRecognition,
    LocalLlm,
}

/// Status of the memory and VRAM budget coordinator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryBudgetStatus {
    pub vram_capacity_mb: u32,
    pub vram_estimated_used_mb: u32,
    pub current_owner: VramOwner,
    pub stt_device_mode: String,
    pub local_llm_loaded: bool,
    pub last_activity_secs_ago: u64,
}

struct InnerCoordinator {
    current_owner: VramOwner,
    last_switch: Instant,
    stt_in_vram: bool,
    llm_in_vram: bool,
}

/// Coordinates VRAM usage between heavy Speech-to-Text (Whisper) and Local LLM (Qwen)
/// on hardware constrained to 4 GB VRAM (RTX 2050).
#[derive(Clone)]
pub struct MemoryCoordinator {
    inner: Arc<Mutex<InnerCoordinator>>,
    vram_budget_mb: u32,
}

impl Default for MemoryCoordinator {
    fn default() -> Self {
        Self::new(4096)
    }
}

impl MemoryCoordinator {
    pub fn new(vram_budget_mb: u32) -> Self {
        Self {
            inner: Arc::new(Mutex::new(InnerCoordinator {
                current_owner: VramOwner::Idle,
                last_switch: Instant::now(),
                stt_in_vram: false,
                llm_in_vram: false,
            })),
            vram_budget_mb,
        }
    }

    /// Claim VRAM priority for Speech-to-Text inference.
    pub fn request_stt_priority(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.current_owner = VramOwner::SpeechRecognition;
        inner.last_switch = Instant::now();
        inner.stt_in_vram = true;
        true
    }

    /// Release STT priority back to Idle or allow LLM.
    pub fn release_stt_priority(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.current_owner == VramOwner::SpeechRecognition {
            inner.current_owner = VramOwner::Idle;
            inner.last_switch = Instant::now();
        }
    }

    /// Claim VRAM priority for Local LLM generation.
    pub fn request_llm_priority(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.current_owner = VramOwner::LocalLlm;
        inner.last_switch = Instant::now();
        inner.llm_in_vram = true;
        true
    }

    /// Release LLM priority when response generation completes.
    pub fn release_llm_priority(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.current_owner == VramOwner::LocalLlm {
            inner.current_owner = VramOwner::Idle;
            inner.last_switch = Instant::now();
        }
    }

    /// Return current status report of memory usage.
    pub fn get_status(&self) -> MemoryBudgetStatus {
        let inner = self.inner.lock().unwrap();
        let elapsed = inner.last_switch.elapsed().as_secs();

        let est_used = match inner.current_owner {
            VramOwner::SpeechRecognition => 1400, // Whisper turbo / GigaAM VRAM footprint
            VramOwner::LocalLlm => 2600,         // Qwen 2.5 3B/4B Q4_K_M VRAM footprint
            VramOwner::Idle => 400,              // OS / UI baseline
        };

        MemoryBudgetStatus {
            vram_capacity_mb: self.vram_budget_mb,
            vram_estimated_used_mb: est_used,
            current_owner: inner.current_owner,
            stt_device_mode: if inner.stt_in_vram { "cuda".into() } else { "cpu".into() },
            local_llm_loaded: inner.llm_in_vram,
            last_activity_secs_ago: elapsed,
        }
    }
}
