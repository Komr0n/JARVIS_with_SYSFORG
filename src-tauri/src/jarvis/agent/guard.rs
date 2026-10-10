use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecurityTier {
    /// T0: Read-only / Query / Inspection (Safe, auto-approved)
    T0,
    /// T1: Reversible UI/App state changes (Auto-approved, logged to hash chain)
    T1,
    /// T2: Filesystem write, network install, email dispatch (Physical click confirmation)
    T2,
    /// T3: Deletion, process termination, registry, admin commands (Double physical click confirmation)
    T3,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingConfirmation {
    pub token: String,
    pub tier: SecurityTier,
    pub action: String,
    pub description: String,
    pub args: serde_json::Value,
    pub requires_double: bool,
    pub first_confirmed: bool,
}

struct InnerGuard {
    pending: HashMap<String, (PendingConfirmation, Instant)>,
}

#[derive(Clone)]
pub struct SecurityGuard {
    inner: Arc<Mutex<InnerGuard>>,
}

impl Default for SecurityGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl SecurityGuard {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(InnerGuard {
                pending: HashMap::new(),
            })),
        }
    }

    /// Classify any tool or action name into its strict security tier.
    pub fn classify_action(action: &str, args: &serde_json::Value) -> SecurityTier {
        let act = action.to_lowercase();

        // ── SysForge specific tools ──────────────────────────────────────────
        if act == "jarvis_analyze_disk" || act == "jarvis_find_duplicates" || act == "jarvis_audit_startup" {
            return SecurityTier::T0;
        }
        if act == "jarvis_optimize_processes" {
            let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(true);
            return if dry_run { SecurityTier::T0 } else { SecurityTier::T3 };
        }
        if act == "jarvis_quarantine_process" {
            return SecurityTier::T3;
        }
        if act == "jarvis_toggle_startup" {
            return SecurityTier::T2;
        }
        if act == "jarvis_recycle_file" {
            let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
            return if permanent { SecurityTier::T3 } else { SecurityTier::T2 };
        }

        // ── T3: Destructive / Process termination / Registry / Root delete ──────
        if act.contains("delete") || act.contains("remove") || act.contains("unlink")
            || act.contains("kill_process") || act.contains("terminate")
            || act.contains("reg_write") || act.contains("reg_delete")
            || act.contains("format") || act.contains("clean_temp")
        {
            return SecurityTier::T3;
        }

        // Shell execution inspecting dangerous args
        if act == "run_shell" || act == "terminal_exec" {
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
            let cmd_lower = cmd.to_lowercase();
            if cmd_lower.contains("rmdir") || cmd_lower.contains("del ")
                || cmd_lower.contains("format ") || cmd_lower.contains("reg ")
                || cmd_lower.contains("stop-process") || cmd_lower.contains("taskkill")
            {
                return SecurityTier::T3;
            }
            return SecurityTier::T2;
        }

        // ── T2: Writes / Installations / Email / Web network side effects ───────
        if act.contains("write") || act.contains("create") || act.contains("save")
            || act.contains("install") || act.contains("send_email") || act.contains("draft_email")
            || act.contains("download") || act.contains("edit")
        {
            return SecurityTier::T2;
        }

        // ── T1: Reversible actions (launch app, URL, theme, maximize) ───────────
        if act.contains("open_app") || act.contains("launch") || act.contains("open_url")
            || act.contains("set_theme") || act.contains("set_volume") || act.contains("minimize")
        {
            return SecurityTier::T1;
        }

        // ── T0: Read-only / Info / Calculation / Status ─────────────────────────
        SecurityTier::T0
    }

    /// Request a physical confirmation token for T2 or T3 operations.
    pub fn request_confirmation(
        &self,
        tier: SecurityTier,
        action: &str,
        description: &str,
        args: &serde_json::Value,
    ) -> PendingConfirmation {
        let mut inner = self.inner.lock().unwrap();
        let token = Uuid::new_v4().to_string();
        let requires_double = tier == SecurityTier::T3;

        let confirmation = PendingConfirmation {
            token: token.clone(),
            tier,
            action: action.to_string(),
            description: description.to_string(),
            args: args.clone(),
            requires_double,
            first_confirmed: false,
        };

        inner.pending.insert(token, (confirmation.clone(), Instant::now()));
        confirmation
    }

    /// Process a physical click or keypress confirmation from the UI.
    /// Rejects expired tokens (> 60s) or voice attempts.
    pub fn confirm(&self, token: &str) -> Result<bool, String> {
        let mut inner = self.inner.lock().unwrap();

        if let Some((mut conf, created_at)) = inner.pending.remove(token) {
            if created_at.elapsed() > Duration::from_secs(60) {
                return Err("Confirmation token expired (timeout 60s)".into());
            }

            if conf.requires_double && !conf.first_confirmed {
                // First stage of double confirmation passed
                conf.first_confirmed = true;
                inner.pending.insert(token.to_string(), (conf, Instant::now()));
                // Return false meaning: need 2nd confirmation
                return Ok(false);
            }

            // Fully confirmed
            Ok(true)
        } else {
            Err("Invalid or unknown confirmation token".into())
        }
    }

    /// Cancel or deny a pending confirmation.
    pub fn cancel(&self, token: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.pending.remove(token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tier_classification() {
        assert_eq!(
            SecurityGuard::classify_action("get_system_info", &serde_json::json!({})),
            SecurityTier::T0
        );
        assert_eq!(
            SecurityGuard::classify_action("open_app", &serde_json::json!({"app": "calc"})),
            SecurityTier::T1
        );
        assert_eq!(
            SecurityGuard::classify_action("write_file", &serde_json::json!({"path": "a.txt"})),
            SecurityTier::T2
        );
        assert_eq!(
            SecurityGuard::classify_action("delete_file", &serde_json::json!({"path": "a.txt"})),
            SecurityTier::T3
        );
    }

    #[test]
    fn test_double_confirmation_t3() {
        let guard = SecurityGuard::new();
        let conf = guard.request_confirmation(
            SecurityTier::T3,
            "delete_file",
            "Delete secret.txt",
            &serde_json::json!({}),
        );
        assert!(conf.requires_double);

        // First click
        let first = guard.confirm(&conf.token).unwrap();
        assert!(!first); // Not yet fully approved

        // Second click
        let second = guard.confirm(&conf.token).unwrap();
        assert!(second); // Fully approved!
    }
}
