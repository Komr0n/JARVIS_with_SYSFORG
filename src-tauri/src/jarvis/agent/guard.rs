use blake3::Hasher;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub const DEFAULT_APPROVAL_TTL_SECS: u64 = 60;
const MAX_TRACKED_TOKENS: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SecurityTier {
    /// T0: Read-only / Query / Inspection (Safe, auto-approved within scope)
    T0,
    /// T1: Reversible UI/App state changes (Auto-approved, logged to hash chain)
    T1,
    /// T2: Filesystem write, recycle, startup toggle, registered launch (Physical click confirmation)
    T2,
    /// T3: Permanent deletion, process termination/quarantine, destructive ops (Double physical click confirmation)
    T3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalState {
    Pending,
    FirstConfirmed,
    Consumed,
    Cancelled,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalContext {
    pub session_id: String,
    pub task_id: String,
    pub requested_by: String,
}

impl Default for ApprovalContext {
    fn default() -> Self {
        Self {
            session_id: "default-session".to_string(),
            task_id: "default-task".to_string(),
            requested_by: "user".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingConfirmation {
    pub token: String,
    pub tier: SecurityTier,
    pub action: String,
    pub description: String,
    pub args: serde_json::Value,
    pub args_hash: String,
    pub session_id: String,
    pub task_id: String,
    pub requested_by: String,
    pub requires_double: bool,
    pub first_confirmed: bool,
    pub state: ApprovalState,
    pub expires_at_unix_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalError {
    InvalidToken,
    AlreadyConsumed,
    Cancelled,
    Expired,
    ActionMismatch,
    ArgsMismatch,
    ContextMismatch,
}

impl ApprovalError {
    pub fn code(&self) -> &'static str {
        match self {
            ApprovalError::InvalidToken => "APPROVAL_INVALID_TOKEN",
            ApprovalError::AlreadyConsumed => "APPROVAL_REPLAY",
            ApprovalError::Cancelled => "APPROVAL_CANCELLED",
            ApprovalError::Expired => "APPROVAL_EXPIRED",
            ApprovalError::ActionMismatch => "APPROVAL_ACTION_MISMATCH",
            ApprovalError::ArgsMismatch => "APPROVAL_ARGS_MISMATCH",
            ApprovalError::ContextMismatch => "APPROVAL_CONTEXT_MISMATCH",
        }
    }
}

impl std::fmt::Display for ApprovalError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApprovalError::InvalidToken => write!(f, "Недействительный или неизвестный токен подтверждения"),
            ApprovalError::AlreadyConsumed => write!(f, "Токен подтверждения уже был использован (повторное использование запрещено)"),
            ApprovalError::Cancelled => write!(f, "Запрос подтверждения был отменён"),
            ApprovalError::Expired => write!(f, "Срок действия токена подтверждения истёк"),
            ApprovalError::ActionMismatch => write!(f, "Токен подтверждения не соответствует запрашиваемому действию"),
            ApprovalError::ArgsMismatch => write!(f, "Аргументы действия изменились после выдачи токена"),
            ApprovalError::ContextMismatch => write!(f, "Контекст сессии/задачи/инициатора не совпадает с токеном"),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ApprovalDecision {
    NeedsSecondConfirmation(PendingConfirmation),
    Approved(PendingConfirmation),
}

struct StoredToken {
    confirmation: PendingConfirmation,
    created_at: Instant,
    ttl: Duration,
}

struct InnerGuard {
    tokens: HashMap<String, StoredToken>,
    order: Vec<String>,
    ttl: Duration,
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

/// Produce a deterministic canonical JSON representation by sorting object keys recursively.
fn canonicalize_json(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut sorted = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.clone(), canonicalize_json(v));
            }
            let mut out = serde_json::Map::new();
            for (k, v) in sorted {
                out.insert(k, v);
            }
            serde_json::Value::Object(out)
        }
        serde_json::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(canonicalize_json).collect())
        }
        other => other.clone(),
    }
}

pub fn hash_action_args(args: &serde_json::Value) -> String {
    let canonical = canonicalize_json(args);
    let serialized = serde_json::to_string(&canonical).unwrap_or_default();
    let mut hasher = Hasher::new();
    hasher.update(serialized.as_bytes());
    hasher.finalize().to_hex().to_string()
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl SecurityGuard {
    pub fn new() -> Self {
        Self::with_ttl(Duration::from_secs(DEFAULT_APPROVAL_TTL_SECS))
    }

    pub fn with_ttl(ttl: Duration) -> Self {
        Self {
            inner: Arc::new(Mutex::new(InnerGuard {
                tokens: HashMap::new(),
                order: Vec::new(),
                ttl,
            })),
        }
    }

    /// Strict fail-closed classification.
    /// Returns `None` for ANY unknown action or missing classification so callers MUST deny execution.
    pub fn classify_action(action: &str, args: &serde_json::Value) -> Option<SecurityTier> {
        let act = action.trim().to_lowercase();
        if act.is_empty() {
            return None;
        }

        match act.as_str() {
            // ── T0: Safe read-only queries and diagnostics ───────────────────────
            "get_system_status"
            | "get_system_info"
            | "get_process_list"
            | "get_processes"
            | "list_available_skills"
            | "discover_app"
            | "ping_host"
            | "traceroute_host"
            | "jarvis_analyze_disk"
            | "jarvis_find_duplicates"
            | "jarvis_audit_startup"
            | "propose_new_skill"
            | "system_info_echo" => Some(SecurityTier::T0),

            "jarvis_optimize_processes" => {
                let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(true);
                Some(if dry_run { SecurityTier::T0 } else { SecurityTier::T3 })
            }

            // ── T1: Reversible UI / whitelisted app launch ───────────────────────
            "open_app"
            | "close_app"
            | "open_system_app"
            | "launch_app"
            | "open_url"
            | "set_theme"
            | "set_background"
            | "set_volume"
            | "minimize"
            | "load_skill" => Some(SecurityTier::T1),

            // ── T2: Controlled side effects requiring explicit confirmation ──────
            "schedule_close_app"
            | "jarvis_toggle_startup"
            | "launch_registered_app"
            | "lock_screen"
            | "write_file"
            | "create_file"
            | "save_file"
            | "edit_file"
            | "download_file"
            | "install_package"
            | "send_email"
            | "draft_email" => Some(SecurityTier::T2),

            "jarvis_recycle_file" => {
                let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
                Some(if permanent { SecurityTier::T3 } else { SecurityTier::T2 })
            }

            "run_shell" | "terminal_exec" => {
                let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
                let cmd_lower = cmd.to_lowercase();
                if cmd_lower.contains("rmdir")
                    || cmd_lower.contains("del ")
                    || cmd_lower.contains("format ")
                    || cmd_lower.contains("reg ")
                    || cmd_lower.contains("stop-process")
                    || cmd_lower.contains("taskkill")
                    || cmd_lower.contains("remove-item")
                    || cmd_lower.contains("rm ")
                {
                    Some(SecurityTier::T3)
                } else {
                    Some(SecurityTier::T2)
                }
            }

            // ── T3: Destructive / Process termination / Quarantine ───────────────
            "delete_file"
            | "close_os_app"
            | "kill_process"
            | "jarvis_quarantine_process" => Some(SecurityTier::T3),

            // Fail-closed: unknown action is NEVER automatically downgraded to T0.
            _ => None,
        }
    }

    /// Request a single-use, TTL-bound confirmation token bound to action, canonical args hash,
    /// session, task, and initiator.
    pub fn request_confirmation_bound(
        &self,
        tier: SecurityTier,
        action: &str,
        description: &str,
        args: &serde_json::Value,
        ctx: &ApprovalContext,
    ) -> PendingConfirmation {
        let mut inner = self.inner.lock().unwrap();
        let token = Uuid::new_v4().to_string();
        let requires_double = tier == SecurityTier::T3;
        let ttl = inner.ttl;
        let args_hash = hash_action_args(args);

        let confirmation = PendingConfirmation {
            token: token.clone(),
            tier,
            action: action.to_string(),
            description: description.to_string(),
            args: args.clone(),
            args_hash,
            session_id: ctx.session_id.clone(),
            task_id: ctx.task_id.clone(),
            requested_by: ctx.requested_by.clone(),
            requires_double,
            first_confirmed: false,
            state: ApprovalState::Pending,
            expires_at_unix_secs: now_unix_secs() + ttl.as_secs(),
        };

        // Keep memory bounded by evicting oldest terminal records first.
        if inner.tokens.len() >= MAX_TRACKED_TOKENS {
            let mut evicted = None;
            for (idx, old_tok) in inner.order.iter().enumerate() {
                if let Some(entry) = inner.tokens.get(old_tok) {
                    if matches!(
                        entry.confirmation.state,
                        ApprovalState::Consumed | ApprovalState::Cancelled | ApprovalState::Expired
                    ) || entry.created_at.elapsed() > entry.ttl
                    {
                        evicted = Some((idx, old_tok.clone()));
                        break;
                    }
                }
            }
            if let Some((idx, old_tok)) = evicted {
                inner.order.remove(idx);
                inner.tokens.remove(&old_tok);
            } else if !inner.order.is_empty() {
                let oldest = inner.order.remove(0);
                inner.tokens.remove(&oldest);
            }
        }

        inner.order.push(token.clone());
        inner.tokens.insert(
            token,
            StoredToken {
                confirmation: confirmation.clone(),
                created_at: Instant::now(),
                ttl,
            },
        );

        confirmation
    }

    /// Convenience wrapper using default approval context.
    pub fn request_confirmation(
        &self,
        tier: SecurityTier,
        action: &str,
        description: &str,
        args: &serde_json::Value,
    ) -> PendingConfirmation {
        self.request_confirmation_bound(tier, action, description, args, &ApprovalContext::default())
    }

    /// Atomically confirm and consume a token using the stored action/args/context.
    /// Used by the backend atomic confirm-and-execute endpoint so the frontend cannot
    /// tamper with arguments or replay a consumed token.
    pub fn confirm_bound_token(&self, token: &str) -> Result<ApprovalDecision, ApprovalError> {
        let mut inner = self.inner.lock().unwrap();
        let stored = inner.tokens.get_mut(token).ok_or(ApprovalError::InvalidToken)?;

        match stored.confirmation.state {
            ApprovalState::Consumed => return Err(ApprovalError::AlreadyConsumed),
            ApprovalState::Cancelled => return Err(ApprovalError::Cancelled),
            ApprovalState::Expired => return Err(ApprovalError::Expired),
            ApprovalState::Pending | ApprovalState::FirstConfirmed => {}
        }

        if stored.created_at.elapsed() > stored.ttl {
            stored.confirmation.state = ApprovalState::Expired;
            return Err(ApprovalError::Expired);
        }

        if stored.confirmation.requires_double && stored.confirmation.state == ApprovalState::Pending {
            stored.confirmation.state = ApprovalState::FirstConfirmed;
            stored.confirmation.first_confirmed = true;
            return Ok(ApprovalDecision::NeedsSecondConfirmation(
                stored.confirmation.clone(),
            ));
        }

        stored.confirmation.state = ApprovalState::Consumed;
        stored.confirmation.first_confirmed = true;
        Ok(ApprovalDecision::Approved(stored.confirmation.clone()))
    }

    /// Atomically verify action, canonical arguments hash, and execution context,
    /// then advance the state machine (`Pending -> FirstConfirmed` or `-> Consumed`).
    pub fn confirm_and_consume(
        &self,
        token: &str,
        expected_action: &str,
        expected_args: &serde_json::Value,
        ctx: &ApprovalContext,
    ) -> Result<ApprovalDecision, ApprovalError> {
        let mut inner = self.inner.lock().unwrap();
        let stored = inner.tokens.get_mut(token).ok_or(ApprovalError::InvalidToken)?;

        match stored.confirmation.state {
            ApprovalState::Consumed => return Err(ApprovalError::AlreadyConsumed),
            ApprovalState::Cancelled => return Err(ApprovalError::Cancelled),
            ApprovalState::Expired => return Err(ApprovalError::Expired),
            ApprovalState::Pending | ApprovalState::FirstConfirmed => {}
        }

        if stored.created_at.elapsed() > stored.ttl {
            stored.confirmation.state = ApprovalState::Expired;
            return Err(ApprovalError::Expired);
        }

        if stored.confirmation.action != expected_action {
            return Err(ApprovalError::ActionMismatch);
        }

        let expected_hash = hash_action_args(expected_args);
        if stored.confirmation.args_hash != expected_hash {
            return Err(ApprovalError::ArgsMismatch);
        }

        if stored.confirmation.session_id != ctx.session_id
            || stored.confirmation.task_id != ctx.task_id
            || stored.confirmation.requested_by != ctx.requested_by
        {
            return Err(ApprovalError::ContextMismatch);
        }

        if stored.confirmation.requires_double && stored.confirmation.state == ApprovalState::Pending {
            stored.confirmation.state = ApprovalState::FirstConfirmed;
            stored.confirmation.first_confirmed = true;
            return Ok(ApprovalDecision::NeedsSecondConfirmation(
                stored.confirmation.clone(),
            ));
        }

        stored.confirmation.state = ApprovalState::Consumed;
        stored.confirmation.first_confirmed = true;
        Ok(ApprovalDecision::Approved(stored.confirmation.clone()))
    }

    /// Cancel or deny a pending confirmation.
    pub fn cancel(&self, token: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(stored) = inner.tokens.get_mut(token) {
            if matches!(
                stored.confirmation.state,
                ApprovalState::Pending | ApprovalState::FirstConfirmed
            ) {
                stored.confirmation.state = ApprovalState::Cancelled;
            }
        }
    }

    /// Inspect current state (for tests and diagnostics).
    pub fn get_state(&self, token: &str) -> Option<ApprovalState> {
        let inner = self.inner.lock().unwrap();
        inner.tokens.get(token).map(|s| s.confirmation.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    #[test]
    fn test_tier_classification_and_fail_closed() {
        assert_eq!(
            SecurityGuard::classify_action("get_system_info", &serde_json::json!({})),
            Some(SecurityTier::T0)
        );
        assert_eq!(
            SecurityGuard::classify_action("open_app", &serde_json::json!({"app": "calc"})),
            Some(SecurityTier::T1)
        );
        assert_eq!(
            SecurityGuard::classify_action("write_file", &serde_json::json!({"path": "a.txt"})),
            Some(SecurityTier::T2)
        );
        assert_eq!(
            SecurityGuard::classify_action("delete_file", &serde_json::json!({"path": "a.txt"})),
            Some(SecurityTier::T3)
        );
        // Fail-closed for unknown actions
        assert_eq!(
            SecurityGuard::classify_action("completely_unknown_action", &serde_json::json!({})),
            None
        );
        assert_eq!(
            SecurityGuard::classify_action("", &serde_json::json!({})),
            None
        );
    }

    #[test]
    fn test_double_confirmation_t3_same_token() {
        let guard = SecurityGuard::new();
        let args = serde_json::json!({"path": "secret.txt", "permanent": true});
        let ctx = ApprovalContext::default();
        let conf = guard.request_confirmation_bound(
            SecurityTier::T3,
            "jarvis_recycle_file",
            "Delete secret.txt",
            &args,
            &ctx,
        );
        assert!(conf.requires_double);
        assert_eq!(conf.state, ApprovalState::Pending);

        let first = guard.confirm_and_consume(&conf.token, "jarvis_recycle_file", &args, &ctx).unwrap();
        match first {
            ApprovalDecision::NeedsSecondConfirmation(updated) => {
                assert_eq!(updated.token, conf.token);
                assert!(updated.first_confirmed);
                assert_eq!(updated.state, ApprovalState::FirstConfirmed);
            }
            _ => panic!("expected NeedsSecondConfirmation"),
        }

        let second = guard.confirm_and_consume(&conf.token, "jarvis_recycle_file", &args, &ctx).unwrap();
        assert!(matches!(second, ApprovalDecision::Approved(_)));
        assert_eq!(guard.get_state(&conf.token), Some(ApprovalState::Consumed));

        // Replay must fail!
        let replay = guard.confirm_and_consume(&conf.token, "jarvis_recycle_file", &args, &ctx);
        assert_eq!(replay.unwrap_err(), ApprovalError::AlreadyConsumed);
    }

    #[test]
    fn test_args_action_and_context_tampering_rejected() {
        let guard = SecurityGuard::new();
        let args = serde_json::json!({"path": "safe.txt", "permanent": false});
        let ctx = ApprovalContext {
            session_id: "s1".into(),
            task_id: "t1".into(),
            requested_by: "agent".into(),
        };
        let conf = guard.request_confirmation_bound(
            SecurityTier::T2,
            "jarvis_recycle_file",
            "Recycle safe.txt",
            &args,
            &ctx,
        );

        let tampered_args = serde_json::json!({"path": "other.txt", "permanent": true});
        assert_eq!(
            guard.confirm_and_consume(&conf.token, "jarvis_recycle_file", &tampered_args, &ctx).unwrap_err(),
            ApprovalError::ArgsMismatch
        );
        assert_eq!(
            guard.confirm_and_consume(&conf.token, "kill_process", &args, &ctx).unwrap_err(),
            ApprovalError::ActionMismatch
        );
        let wrong_ctx = ApprovalContext { session_id: "s2".into(), ..ctx.clone() };
        assert_eq!(
            guard.confirm_and_consume(&conf.token, "jarvis_recycle_file", &args, &wrong_ctx).unwrap_err(),
            ApprovalError::ContextMismatch
        );
        // Key order in JSON should NOT break valid approval
        let reordered = serde_json::json!({"permanent": false, "path": "safe.txt"});
        assert!(guard.confirm_and_consume(&conf.token, "jarvis_recycle_file", &reordered, &ctx).is_ok());
    }

    #[test]
    fn test_ttl_expiration_and_cancellation() {
        let guard = SecurityGuard::with_ttl(Duration::from_millis(25));
        let args = serde_json::json!({"path": "a.txt"});
        let conf = guard.request_confirmation(SecurityTier::T2, "write_file", "write", &args);
        thread::sleep(Duration::from_millis(45));
        assert_eq!(guard.confirm_bound_token(&conf.token).unwrap_err(), ApprovalError::Expired);

        let guard2 = SecurityGuard::new();
        let conf2 = guard2.request_confirmation(SecurityTier::T2, "write_file", "write", &args);
        guard2.cancel(&conf2.token);
        assert_eq!(guard2.confirm_bound_token(&conf2.token).unwrap_err(), ApprovalError::Cancelled);
    }

    #[test]
    fn test_concurrent_consume_allows_only_one_winner() {
        let guard = SecurityGuard::new();
        let args = serde_json::json!({"item_id": "HKCU\\Run:Demo", "enable": false});
        let conf = guard.request_confirmation(SecurityTier::T2, "jarvis_toggle_startup", "toggle", &args);

        let g1 = guard.clone();
        let g2 = guard.clone();
        let t1 = conf.token.clone();
        let t2 = conf.token.clone();
        let a1 = args.clone();
        let a2 = args.clone();

        let h1 = thread::spawn(move || g1.confirm_and_consume(&t1, "jarvis_toggle_startup", &a1, &ApprovalContext::default()));
        let h2 = thread::spawn(move || g2.confirm_and_consume(&t2, "jarvis_toggle_startup", &a2, &ApprovalContext::default()));

        let r1 = h1.join().unwrap();
        let r2 = h2.join().unwrap();

        let winners = [r1.is_ok(), r2.is_ok()].into_iter().filter(|x| *x).count();
        let replays = [
            r1.as_ref().err() == Some(&ApprovalError::AlreadyConsumed),
            r2.as_ref().err() == Some(&ApprovalError::AlreadyConsumed),
        ]
        .into_iter()
        .filter(|x| *x)
        .count();

        assert_eq!(winners, 1);
        assert_eq!(replays, 1);
    }
}
