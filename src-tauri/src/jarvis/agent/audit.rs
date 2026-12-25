use crate::jarvis::brain::redaction::Redactor;
use super::guard::SecurityTier;
use blake3::Hasher;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const MAX_PERSISTED_ENTRIES: usize = 5_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditEntry {
    pub id: u64,
    pub timestamp: u64,
    pub tier: SecurityTier,
    pub action: String,
    pub details: String,
    pub args_hash: String,
    pub user_confirmed: bool,
    pub prev_hash: String,
    pub entry_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditIntegrityStatus {
    pub valid: bool,
    pub corrupted: bool,
    pub entry_count: usize,
    pub persistent: bool,
}

struct AuditState {
    entries: Vec<AuditEntry>,
    corrupted: bool,
    persist_path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct AuditLedger {
    state: Arc<Mutex<AuditState>>,
}

impl Default for AuditLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl AuditLedger {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(AuditState {
                entries: Vec::new(),
                corrupted: false,
                persist_path: None,
            })),
        }
    }

    /// Create a file-backed audit ledger. Loads existing entries and checks Blake3 hash chain.
    /// If the existing file is unreadable or fails integrity verification, `corrupted` is set true
    /// without silently wiping or trusting the tampered chain.
    pub fn with_file(path: PathBuf) -> Self {
        let mut entries = Vec::new();
        let mut corrupted = false;

        if path.exists() {
            match fs::read_to_string(&path) {
                Ok(raw) => match serde_json::from_str::<Vec<AuditEntry>>(&raw) {
                    Ok(loaded) => {
                        if verify_slice_integrity(&loaded) {
                            entries = loaded;
                        } else {
                            corrupted = true;
                        }
                    }
                    Err(_) => {
                        corrupted = true;
                    }
                },
                Err(_) => {
                    corrupted = true;
                }
            }
        }

        Self {
            state: Arc::new(Mutex::new(AuditState {
                entries,
                corrupted,
                persist_path: Some(path),
            })),
        }
    }

    fn calculate_entry_hash(
        id: u64,
        timestamp: u64,
        prev_hash: &str,
        tier: SecurityTier,
        action: &str,
        args_hash: &str,
        user_confirmed: bool,
    ) -> String {
        let mut hasher = Hasher::new();
        hasher.update(id.to_string().as_bytes());
        hasher.update(b":");
        hasher.update(timestamp.to_string().as_bytes());
        hasher.update(b":");
        hasher.update(prev_hash.as_bytes());
        hasher.update(b":");
        hasher.update(format!("{:?}", tier).as_bytes());
        hasher.update(b":");
        hasher.update(action.as_bytes());
        hasher.update(b":");
        hasher.update(args_hash.as_bytes());
        hasher.update(b":");
        hasher.update(if user_confirmed { b"1" } else { b"0" });
        hasher.finalize().to_hex().to_string()
    }

    pub fn record(
        &self,
        tier: SecurityTier,
        action: &str,
        details: &str,
        args_json: &serde_json::Value,
        user_confirmed: bool,
    ) -> AuditEntry {
        let mut st = self.state.lock().unwrap();
        let id = st.entries.last().map(|e| e.id + 1).unwrap_or(1);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let prev_hash = st
            .entries
            .last()
            .map(|e| e.entry_hash.clone())
            .unwrap_or_else(|| GENESIS_HASH.to_string());

        let args_hash = super::guard::hash_action_args(args_json);
        let safe_details = Redactor::sanitize(details);

        let entry_hash = Self::calculate_entry_hash(
            id,
            timestamp,
            &prev_hash,
            tier,
            action,
            &args_hash,
            user_confirmed,
        );

        let entry = AuditEntry {
            id,
            timestamp,
            tier,
            action: action.to_string(),
            details: safe_details,
            args_hash,
            user_confirmed,
            prev_hash,
            entry_hash,
        };

        st.entries.push(entry.clone());
        if st.entries.len() > MAX_PERSISTED_ENTRIES {
            let overflow = st.entries.len() - MAX_PERSISTED_ENTRIES;
            st.entries.drain(0..overflow);
        }

        // Only overwrite the backing file if the existing chain was valid (preserve corrupted evidence!).
        if !st.corrupted {
            if let Some(ref path) = st.persist_path {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if let Ok(json) = serde_json::to_vec_pretty(&st.entries) {
                    let tmp = path.with_extension("tmp");
                    if fs::write(&tmp, json).is_ok() {
                        let _ = fs::rename(&tmp, path);
                    }
                }
            }
        }

        entry
    }

    pub fn verify_integrity(&self) -> bool {
        let st = self.state.lock().unwrap();
        !st.corrupted && verify_slice_integrity(&st.entries)
    }

    pub fn integrity_status(&self) -> AuditIntegrityStatus {
        let st = self.state.lock().unwrap();
        AuditIntegrityStatus {
            valid: !st.corrupted && verify_slice_integrity(&st.entries),
            corrupted: st.corrupted,
            entry_count: st.entries.len(),
            persistent: st.persist_path.is_some(),
        }
    }

    pub fn get_last_id(&self) -> Option<u64> {
        let st = self.state.lock().unwrap();
        st.entries.last().map(|e| e.id)
    }

    pub fn get_recent_entries(&self, limit: usize) -> Vec<AuditEntry> {
        let st = self.state.lock().unwrap();
        let total = st.entries.len();
        let start = total.saturating_sub(limit);
        st.entries[start..].to_vec()
    }
}

fn verify_slice_integrity(entries: &[AuditEntry]) -> bool {
    let Some(first) = entries.first() else {
        return true;
    };
    // If the chain started at genesis, enforce genesis prev_hash; if truncated from a rolling window,
    // verify continuity across all retained entries.
    let mut expected_prev = if first.id == 1 {
        GENESIS_HASH.to_string()
    } else {
        first.prev_hash.clone()
    };

    for entry in entries {
        if entry.prev_hash != expected_prev {
            return false;
        }
        let computed = AuditLedger::calculate_entry_hash(
            entry.id,
            entry.timestamp,
            &entry.prev_hash,
            entry.tier,
            &entry.action,
            &entry.args_hash,
            entry.user_confirmed,
        );
        if computed != entry.entry_hash {
            return false;
        }
        expected_prev = entry.entry_hash.clone();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn test_audit_hash_chain_integrity() {
        let ledger = AuditLedger::new();
        ledger.record(SecurityTier::T0, "get_time", "read time", &serde_json::json!({}), false);
        ledger.record(SecurityTier::T1, "open_app", "open notepad", &serde_json::json!({"app": "notepad"}), false);
        ledger.record(SecurityTier::T2, "create_file", "write file", &serde_json::json!({"path": "test.txt"}), true);

        assert!(ledger.verify_integrity());
        assert_eq!(ledger.get_recent_entries(10).len(), 3);
    }

    #[test]
    fn test_audit_redacts_secrets_and_detects_tampering() {
        let ledger = AuditLedger::new();
        let entry = ledger.record(
            SecurityTier::T2,
            "test_secret",
            "called with key sk-abcdef12345678901234567890 and password=\"TopSecret123\"",
            &serde_json::json!({"api_key": "sk-abcdef12345678901234567890"}),
            false,
        );
        assert!(!entry.details.contains("sk-abcdef12345678901234567890"));
        assert!(!entry.details.contains("TopSecret123"));
        assert!(entry.details.contains("[REDACTED_OPENAI_KEY]"));
        assert!(entry.details.contains("[REDACTED_PASSWORD]"));
        assert!(ledger.verify_integrity());

        {
            let mut st = ledger.state.lock().unwrap();
            st.entries[0].action = "tampered_action".into();
        }
        assert!(!ledger.verify_integrity());
    }

    #[test]
    fn test_audit_persists_and_detects_corrupted_file() {
        let path = std::env::temp_dir().join(format!("jarvis_audit_test_{}.json", Uuid::new_v4()));
        {
            let ledger = AuditLedger::with_file(path.clone());
            ledger.record(SecurityTier::T0, "a1", "first", &serde_json::json!({}), false);
            ledger.record(SecurityTier::T2, "a2", "second", &serde_json::json!({"x": 1}), true);
        }

        let reloaded = AuditLedger::with_file(path.clone());
        let status = reloaded.integrity_status();
        assert!(status.valid);
        assert!(!status.corrupted);
        assert_eq!(status.entry_count, 2);
        assert!(status.persistent);

        // Corrupt file and verify reload flags corruption instead of trusting or wiping it
        fs::write(&path, "{broken json").unwrap();
        let bad = AuditLedger::with_file(path.clone());
        assert!(bad.integrity_status().corrupted);
        assert!(!bad.verify_integrity());
        let _ = fs::remove_file(&path);
    }
}
