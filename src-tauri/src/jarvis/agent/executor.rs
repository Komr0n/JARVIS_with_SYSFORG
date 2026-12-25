use super::commands::{execute_verified_action_cancellable, ActionExecutionOutcome, AUDIT, GUARD};
use super::guard::{ApprovalContext, ApprovalDecision, SecurityTier};
use super::permission_policy::{self, PolicyDecision};
use crate::jarvis::tools::{
    validate_call, ToolCall, ToolError, ToolErrorCode, ToolRegistry, ToolResult, ToolResultStatus,
    ToolSource, TrustLevel, TOOL_REGISTRY,
};
use once_cell::sync::Lazy;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

pub const MAX_TOOL_RESULT_BYTES: usize = 128_000;

static ACTIVE_CANCELLATIONS: Lazy<Mutex<HashMap<String, Arc<AtomicBool>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn register_cancellation(call_id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = ACTIVE_CANCELLATIONS.lock() {
        map.insert(call_id.to_string(), flag.clone());
    }
    flag
}

pub fn cancel_execution(call_id: &str) -> bool {
    if let Ok(map) = ACTIVE_CANCELLATIONS.lock() {
        if let Some(flag) = map.get(call_id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
    }
    false
}

pub fn finish_cancellation(call_id: &str) {
    if let Ok(mut map) = ACTIVE_CANCELLATIONS.lock() {
        map.remove(call_id);
    }
}

fn map_error_code(code: Option<&str>) -> ToolErrorCode {
    match code.unwrap_or("") {
        "UNKNOWN_ACTION" | "UNKNOWN_TOOL" => ToolErrorCode::UnknownTool,
        "APPROVAL_EXPIRED" => ToolErrorCode::ApprovalExpired,
        "APPROVAL_REPLAY" => ToolErrorCode::ApprovalReplay,
        "APPROVAL_ACTION_MISMATCH"
        | "APPROVAL_ARGS_MISMATCH"
        | "APPROVAL_CONTEXT_MISMATCH" => ToolErrorCode::ApprovalMismatch,
        "APPROVAL_CANCELLED" => ToolErrorCode::Cancelled,
        "SHELL_NOT_SUPPORTED" => ToolErrorCode::NotSupported,
        _ => ToolErrorCode::PermissionDenied,
    }
}

fn cap_result_data(data: Option<serde_json::Value>) -> (Option<serde_json::Value>, bool) {
    let Some(val) = data else {
        return (None, false);
    };
    let serialized = serde_json::to_vec(&val).unwrap_or_default();
    if serialized.len() <= MAX_TOOL_RESULT_BYTES {
        (Some(val), false)
    } else {
        let preview = String::from_utf8_lossy(&serialized[..MAX_TOOL_RESULT_BYTES.min(serialized.len())]).to_string();
        (
            Some(serde_json::json!({
                "truncated": true,
                "original_bytes": serialized.len(),
                "limit_bytes": MAX_TOOL_RESULT_BYTES,
                "preview": preview,
            })),
            true,
        )
    }
}

fn make_error_result(
    call: &ToolCall,
    status: ToolResultStatus,
    code: ToolErrorCode,
    message: impl Into<String>,
    started_at_ms: u64,
    start: Instant,
    source: ToolSource,
    side_effects: bool,
    audit_record_id: Option<u64>,
) -> ToolResult {
    let msg = message.into();
    ToolResult {
        call_id: call.call_id.clone(),
        task_id: call.task_id.clone(),
        tool_id: call.tool_id.clone(),
        status,
        data: None,
        message: Some(msg.clone()),
        error: Some(ToolError {
            code,
            message: msg,
            retryable: false,
        }),
        started_at_ms,
        finished_at_ms: now_ms(),
        duration_ms: start.elapsed().as_millis() as u64,
        side_effects,
        audit_record_id,
        source,
        trust_level: TrustLevel::UntrustedData,
    }
}

/// Unified execution pipeline:
/// Registry Lookup -> Schema Validation -> Domain Validation -> Permission Policy
/// -> Approval Manager (if required) -> Cancellation Check -> Tool Executor
/// -> Result Validation & Size Limit -> Audit Logger -> ToolResult.
pub fn execute_pipeline_with_registry(
    registry: &ToolRegistry,
    call: ToolCall,
    confirmation_token: Option<String>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> ToolResult {
    let started_at_ms = now_ms();
    let start = Instant::now();

    // 1–3. Registry lookup + Schema validation + Domain validation
    let def = match validate_call(registry, &call) {
        Ok(d) => d,
        Err(val_err) => {
            let entry = AUDIT.record(
                SecurityTier::T3,
                "validation_rejected",
                &format!("Rejected '{}' ({:?}): {}", call.tool_id, val_err.code, val_err.message),
                &call.arguments,
                false,
            );
            let status = if val_err.code == ToolErrorCode::UnknownTool {
                ToolResultStatus::Denied
            } else {
                ToolResultStatus::ValidationError
            };
            return make_error_result(
                &call,
                status,
                val_err.code,
                val_err.message,
                started_at_ms,
                start,
                ToolSource::BuiltIn,
                false,
                Some(entry.id),
            );
        }
    };

    // 4. Permission Policy
    let (tier, approval_reason) = match permission_policy::evaluate(&def, &call.arguments, &call.requested_by) {
        PolicyDecision::Allow { tier } => (tier, None),
        PolicyDecision::RequireApproval { tier, reason } => (tier, Some(reason)),
        PolicyDecision::Deny { code, reason } => {
            let entry = AUDIT.record(
                SecurityTier::T3,
                "policy_denied",
                &format!("Policy denied '{}' ({}): {}", call.tool_id, code, reason),
                &call.arguments,
                false,
            );
            return make_error_result(
                &call,
                ToolResultStatus::Denied,
                ToolErrorCode::PermissionDenied,
                reason,
                started_at_ms,
                start,
                def.source,
                false,
                Some(entry.id),
            );
        }
    };

    // 5. Approval Manager (if required)
    let ctx = ApprovalContext {
        session_id: call.session_id.clone(),
        task_id: call.task_id.clone(),
        requested_by: call.requested_by.clone(),
    };
    let mut user_confirmed = false;

    if let Some(reason) = approval_reason {
        if let Some(ref tok) = confirmation_token {
            match GUARD.confirm_and_consume(tok, &call.tool_id, &call.arguments, &ctx) {
                Ok(ApprovalDecision::Approved(_)) => {
                    user_confirmed = true;
                }
                Ok(ApprovalDecision::NeedsSecondConfirmation(updated)) => {
                    return ToolResult {
                        call_id: call.call_id,
                        task_id: call.task_id,
                        tool_id: call.tool_id,
                        status: ToolResultStatus::ConfirmationRequired,
                        data: Some(serde_json::json!({ "confirmation": updated })),
                        message: Some(updated.description),
                        error: Some(ToolError {
                            code: ToolErrorCode::ApprovalRequired,
                            message: "Требуется повторное подтверждение (T3)".into(),
                            retryable: false,
                        }),
                        started_at_ms,
                        finished_at_ms: now_ms(),
                        duration_ms: start.elapsed().as_millis() as u64,
                        side_effects: false,
                        audit_record_id: None,
                        source: def.source,
                        trust_level: TrustLevel::TrustedInternal,
                    };
                }
                Err(app_err) => {
                    let entry = AUDIT.record(
                        tier,
                        "approval_rejected",
                        &format!("Approval rejected ({}): {}", app_err.code(), app_err),
                        &call.arguments,
                        false,
                    );
                    return make_error_result(
                        &call,
                        ToolResultStatus::Denied,
                        map_error_code(Some(app_err.code())),
                        app_err.to_string(),
                        started_at_ms,
                        start,
                        def.source,
                        false,
                        Some(entry.id),
                    );
                }
            }
        } else {
            let pending = GUARD.request_confirmation_bound(tier, &call.tool_id, &reason, &call.arguments, &ctx);
            return ToolResult {
                call_id: call.call_id,
                task_id: call.task_id,
                tool_id: call.tool_id,
                status: ToolResultStatus::ConfirmationRequired,
                data: Some(serde_json::json!({ "confirmation": pending })),
                message: Some(reason.clone()),
                error: Some(ToolError {
                    code: ToolErrorCode::ApprovalRequired,
                    message: reason,
                    retryable: false,
                }),
                started_at_ms,
                finished_at_ms: now_ms(),
                duration_ms: start.elapsed().as_millis() as u64,
                side_effects: false,
                audit_record_id: None,
                source: def.source,
                trust_level: TrustLevel::TrustedInternal,
            };
        }
    }

    // 6. Cancellation check before execution
    if let Some(ref flag) = cancel_flag {
        if flag.load(Ordering::SeqCst) {
            let entry = AUDIT.record(
                tier,
                "execution_cancelled",
                &format!("Cancelled '{}' before execution", call.tool_id),
                &call.arguments,
                user_confirmed,
            );
            return make_error_result(
                &call,
                ToolResultStatus::Cancelled,
                ToolErrorCode::Cancelled,
                "Выполнение инструмента отменено до запуска",
                started_at_ms,
                start,
                def.source,
                false,
                Some(entry.id),
            );
        }
    }

    // 7. Execute
    let outcome = match execute_verified_action_cancellable(
        tier,
        &call.tool_id,
        &call.arguments,
        user_confirmed,
        cancel_flag.as_deref(),
    ) {
        Ok(o) => o,
        Err(exec_err) => {
            let entry = AUDIT.record(
                tier,
                "execution_failed",
                &format!("Execution error in '{}': {}", call.tool_id, exec_err),
                &call.arguments,
                user_confirmed,
            );
            return make_error_result(
                &call,
                ToolResultStatus::Failed,
                ToolErrorCode::ExecutionFailed,
                exec_err,
                started_at_ms,
                start,
                def.source,
                def.side_effects,
                Some(entry.id),
            );
        }
    };

    let audit_id = AUDIT.get_last_id();

    // 8. Result validation + size capping
    match outcome {
        ActionExecutionOutcome::Success { message, data } => {
            let (capped_data, _truncated) = cap_result_data(data);
            ToolResult {
                call_id: call.call_id,
                task_id: call.task_id,
                tool_id: call.tool_id,
                status: ToolResultStatus::Success,
                data: capped_data,
                message: Some(message),
                error: None,
                started_at_ms,
                finished_at_ms: now_ms(),
                duration_ms: start.elapsed().as_millis() as u64,
                side_effects: def.side_effects,
                audit_record_id: audit_id,
                source: def.source,
                trust_level: if def.side_effects || def.source != ToolSource::BuiltIn || def.read_only_follow_up {
                    TrustLevel::UntrustedData
                } else {
                    TrustLevel::TrustedInternal
                },
            }
        }
        ActionExecutionOutcome::Denied { reason, code } => {
            let is_cancelled = reason.starts_with("CANCELLED:");
            make_error_result(
                &call,
                if is_cancelled { ToolResultStatus::Cancelled } else { ToolResultStatus::Denied },
                if is_cancelled { ToolErrorCode::Cancelled } else { map_error_code(code.as_deref()) },
                reason,
                started_at_ms,
                start,
                def.source,
                def.side_effects,
                audit_id,
            )
        }
        ActionExecutionOutcome::ConfirmationRequired { confirmation } => ToolResult {
            call_id: call.call_id,
            task_id: call.task_id,
            tool_id: call.tool_id,
            status: ToolResultStatus::ConfirmationRequired,
            data: Some(serde_json::json!({ "confirmation": confirmation })),
            message: Some(confirmation.description),
            error: Some(ToolError {
                code: ToolErrorCode::ApprovalRequired,
                message: "Требуется подтверждение".into(),
                retryable: false,
            }),
            started_at_ms,
            finished_at_ms: now_ms(),
            duration_ms: start.elapsed().as_millis() as u64,
            side_effects: false,
            audit_record_id: None,
            source: def.source,
            trust_level: TrustLevel::TrustedInternal,
        },
    }
}

pub async fn execute_pipeline_async(
    call: ToolCall,
    confirmation_token: Option<String>,
    cancel_flag: Arc<AtomicBool>,
) -> ToolResult {
    let timeout_ms = TOOL_REGISTRY
        .get(&call.tool_id)
        .map(|d| d.timeout_ms)
        .unwrap_or(30_000)
        .clamp(1_000, 300_000);

    let call_clone = call.clone();
    let flag_clone = cancel_flag.clone();
    let handle = tokio::task::spawn_blocking(move || {
        execute_pipeline(call_clone, confirmation_token, Some(flag_clone))
    });

    match tokio::time::timeout(std::time::Duration::from_millis(timeout_ms), handle).await {
        Ok(Ok(res)) => res,
        Ok(Err(join_err)) => {
            let entry = AUDIT.record(
                SecurityTier::T3,
                "execution_panicked",
                &format!("Worker join error in '{}': {}", call.tool_id, join_err),
                &call.arguments,
                false,
            );
            make_error_result(
                &call,
                ToolResultStatus::Failed,
                ToolErrorCode::ExecutionFailed,
                format!("Ошибка выполнения инструмента: {}", join_err),
                now_ms(),
                Instant::now(),
                ToolSource::BuiltIn,
                false,
                Some(entry.id),
            )
        }
        Err(_) => {
            // Signal cooperative cancellation to the blocking worker.
            cancel_flag.store(true, Ordering::SeqCst);
            let entry = AUDIT.record(
                SecurityTier::T2,
                "execution_timeout",
                &format!("Tool '{}' timed out after {} ms", call.tool_id, timeout_ms),
                &call.arguments,
                false,
            );
            make_error_result(
                &call,
                ToolResultStatus::Timeout,
                ToolErrorCode::Timeout,
                format!("Превышен тайм-аут выполнения инструмента ({} мс)", timeout_ms),
                now_ms(),
                Instant::now(),
                TOOL_REGISTRY
                    .get(&call.tool_id)
                    .map(|d| d.source)
                    .unwrap_or(ToolSource::BuiltIn),
                false,
                Some(entry.id),
            )
        }
    }
}

pub fn execute_pipeline(
    call: ToolCall,
    confirmation_token: Option<String>,
    cancel_flag: Option<Arc<AtomicBool>>,
) -> ToolResult {
    execute_pipeline_with_registry(&TOOL_REGISTRY, call, confirmation_token, cancel_flag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jarvis::tools::DEFAULT_CONTRACT_VERSION;
    use serde_json::json;

    fn sample_call(tool_id: &str, args: serde_json::Value) -> ToolCall {
        ToolCall {
            tool_id: tool_id.into(),
            arguments: args,
            call_id: "call-1".into(),
            task_id: "task-1".into(),
            session_id: "sess-1".into(),
            requested_by: "agent".into(),
            contract_version: DEFAULT_CONTRACT_VERSION.into(),
        }
    }

    #[test]
    fn test_pipeline_rejects_unknown_and_invalid_calls() {
        let reg = ToolRegistry::with_builtins();
        let unknown = execute_pipeline_with_registry(&reg, sample_call("bypass_tool", json!({})), None, None);
        assert_eq!(unknown.status, ToolResultStatus::Denied);
        assert_eq!(unknown.error.unwrap().code, ToolErrorCode::UnknownTool);

        let bad_args = execute_pipeline_with_registry(&reg, sample_call("ping_host", json!({"host": "bad;cmd"})), None, None);
        assert_eq!(bad_args.status, ToolResultStatus::ValidationError);
        assert_eq!(bad_args.error.unwrap().code, ToolErrorCode::DomainValidation);
    }

    #[test]
    fn test_pipeline_cancellation_and_result_size_cap() {
        let reg = ToolRegistry::with_builtins();
        let flag = Arc::new(AtomicBool::new(true));
        let cancelled = execute_pipeline_with_registry(&reg, sample_call("open_app", json!({"appId": "terminal"})), None, Some(flag));
        assert_eq!(cancelled.status, ToolResultStatus::Cancelled);
        assert_eq!(cancelled.error.unwrap().code, ToolErrorCode::Cancelled);

        let huge = json!({ "blob": "x".repeat(MAX_TOOL_RESULT_BYTES + 1000) });
        let (capped, truncated) = cap_result_data(Some(huge));
        assert!(truncated);
        assert_eq!(capped.unwrap()["truncated"], true);
    }

    #[test]
    fn test_pipeline_delegates_ui_tool_after_validation_and_marks_untrusted_data() {
        let reg = ToolRegistry::with_builtins();
        let res = execute_pipeline_with_registry(&reg, sample_call("set_theme", json!({"theme": "dark"})), None, None);
        assert_eq!(res.status, ToolResultStatus::Success);
        assert_eq!(res.data.unwrap()["delegate_to_ui"], true);
        assert!(res.audit_record_id.is_some());
    }
}
