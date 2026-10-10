use super::guard::SecurityTier;
use blake3::Hasher;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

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

#[derive(Clone)]
pub struct AuditLedger {
    entries: Arc<Mutex<Vec<AuditEntry>>>,
}

impl Default for AuditLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl AuditLedger {
    pub fn new() -> Self {
        Self {
            entries: Arc::new(Mutex::new(Vec::new())),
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
        let mut ledger = self.entries.lock().unwrap();
        let id = ledger.len() as u64 + 1;
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let prev_hash = ledger
            .last()
            .map(|e| e.entry_hash.clone())
            .unwrap_or_else(|| GENESIS_HASH.to_string());

        let args_hash = blake3::hash(args_json.to_string().as_bytes()).to_hex().to_string();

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
            details: details.to_string(),
            args_hash,
            user_confirmed,
            prev_hash,
            entry_hash,
        };

        ledger.push(entry.clone());
        entry
    }

    /// Verifies the cryptographic integrity of the entire hash chain.
    pub fn verify_integrity(&self) -> bool {
        let ledger = self.entries.lock().unwrap();
        let mut expected_prev = GENESIS_HASH.to_string();

        for entry in ledger.iter() {
            if entry.prev_hash != expected_prev {
                return false;
            }

            let computed = Self::calculate_entry_hash(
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

    pub fn get_recent_entries(&self, limit: usize) -> Vec<AuditEntry> {
        let ledger = self.entries.lock().unwrap();
        let total = ledger.len();
        let start = total.saturating_sub(limit);
        ledger[start..].to_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audit_hash_chain_integrity() {
        let ledger = AuditLedger::new();
        ledger.record(SecurityTier::T0, "get_time", "read time", &serde_json::json!({}), false);
        ledger.record(SecurityTier::T1, "open_app", "open notepad", &serde_json::json!({"app": "notepad"}), false);
        ledger.record(SecurityTier::T2, "create_file", "write file", &serde_json::json!({"path": "test.txt"}), true);

        assert!(ledger.verify_integrity());
        assert_eq!(ledger.get_recent_entries(10).len(), 3);
    }
}
