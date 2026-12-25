use super::executor::{
    cancel_execution, execute_pipeline, execute_pipeline_async, finish_cancellation,
    register_cancellation,
};
use super::app_launcher::AppLauncher;
use crate::jarvis::tools::{ToolCall, ToolResult, ToolResultStatus, DEFAULT_CONTRACT_VERSION};
use super::audit::{AuditEntry, AuditIntegrityStatus, AuditLedger};
use std::sync::atomic::AtomicBool;
use super::fs_scope::{FsPermission, FsScopeGrant, FsScopeManager};
use super::guard::{ApprovalDecision, PendingConfirmation, SecurityGuard, SecurityTier};
use super::mcp::McpManager;
use super::terminal_guard::TerminalGuard;
use crate::jarvis::platform::{get_platform, PlatformApi};

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

pub static AUDIT: Lazy<AuditLedger> = Lazy::new(|| {
    if let Some(dir) = dirs::data_dir() {
        AuditLedger::with_file(dir.join("sysforge").join("agent-audit-v1.json"))
    } else {
        AuditLedger::new()
    }
});
pub static GUARD: Lazy<SecurityGuard> = Lazy::new(SecurityGuard::new);
pub static FS_SCOPES: Lazy<FsScopeManager> = Lazy::new(FsScopeManager::new);
static LAUNCHER: Lazy<AppLauncher> = Lazy::new(AppLauncher::with_defaults);
static MCP: Lazy<McpManager> = Lazy::new(McpManager::new);
static PLATFORM: Lazy<Box<dyn PlatformApi>> = Lazy::new(get_platform);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ActionExecutionOutcome {
    Success {
        message: String,
        data: Option<serde_json::Value>,
    },
    ConfirmationRequired {
        confirmation: PendingConfirmation,
    },
    Denied {
        reason: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmStatus {
    pub fully_approved: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub confirmation: Option<PendingConfirmation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<ActionExecutionOutcome>,
}

fn denied(code: &str, reason: impl Into<String>) -> ActionExecutionOutcome {
    ActionExecutionOutcome::Denied {
        reason: reason.into(),
        code: Some(code.to_string()),
    }
}

/// Core execution dispatcher (only called AFTER classification, permission policy, and approval check).
pub(crate) fn execute_verified_action(
    tier: SecurityTier,
    action: &str,
    args: &serde_json::Value,
    user_confirmed: bool,
) -> Result<ActionExecutionOutcome, String> {
    execute_verified_action_cancellable(tier, action, args, user_confirmed, None)
}

pub(crate) fn execute_verified_action_cancellable(
    tier: SecurityTier,
    action: &str,
    args: &serde_json::Value,
    user_confirmed: bool,
    cancel_flag: Option<&AtomicBool>,
) -> Result<ActionExecutionOutcome, String> {
    match action {
        "launch_app" | "open_system_app" => {
            let app_query = args
                .get("app")
                .or_else(|| args.get("appId"))
                .or_else(|| args.get("program"))
                .and_then(|v| v.as_str())
                .unwrap_or("");

            if let Some(whitelisted) = LAUNCHER.resolve_app(app_query) {
                match PLATFORM.launch_app(&whitelisted.executable, &whitelisted.default_args) {
                    Ok(pid) => {
                        AUDIT.record(
                            tier,
                            action,
                            &format!("Launched {} (PID {})", whitelisted.name, pid),
                            args,
                            user_confirmed,
                        );
                        Ok(ActionExecutionOutcome::Success {
                            message: format!("Приложение '{}' запущено (PID {})", whitelisted.name, pid),
                            data: Some(serde_json::json!({ "pid": pid, "app": whitelisted.name })),
                        })
                    }
                    Err(e) => {
                        AUDIT.record(tier, action, &format!("Launch failed: {}", e), args, user_confirmed);
                        Ok(denied("LAUNCH_FAILED", format!("Не удалось запустить приложение: {}", e)))
                    }
                }
            } else {
                AUDIT.record(
                    tier,
                    action,
                    &format!("Denied non-whitelisted app '{}'", app_query),
                    args,
                    user_confirmed,
                );
                Ok(denied(
                    "APP_NOT_WHITELISTED",
                    format!(
                        "Приложение '{}' отсутствует в белом списке разрешенных программ jarvis-apps.json",
                        app_query
                    ),
                ))
            }
        }

        "run_shell" | "terminal_exec" => {
            let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
            if let Err(blocked_err) = TerminalGuard::validate_command(cmd) {
                AUDIT.record(
                    SecurityTier::T3,
                    "blocked_shell",
                    &format!("BLOCKED: {}", cmd),
                    args,
                    user_confirmed,
                );
                return Ok(denied("SHELL_BLOCKED", blocked_err));
            }
            AUDIT.record(
                tier,
                action,
                "Denied direct shell execution via agent_execute_action (not wired to PTY executor)",
                args,
                user_confirmed,
            );
            Ok(denied(
                "SHELL_NOT_SUPPORTED",
                "Прямое выполнение shell через agent_execute_action отключено; используйте интерактивный терминал.",
            ))
        }

        "open_url" => {
            let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Ok(denied("INVALID_URL", "URL должен начинаться с http:// или https://"));
            }
            match PLATFORM.open_url(url) {
                Ok(_) => {
                    AUDIT.record(tier, action, &format!("Opened URL: {}", url), args, user_confirmed);
                    Ok(ActionExecutionOutcome::Success {
                        message: format!("Открыт адрес {}", url),
                        data: None,
                    })
                }
                Err(e) => Ok(denied("OPEN_URL_FAILED", e)),
            }
        }

        "jarvis_analyze_disk" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2).min(8) as usize;
            match super::sysforge_tools::analyze_disk_scoped_cancellable(&FS_SCOPES, path, depth, cancel_flag) {
                Ok(res) => {
                    AUDIT.record(tier, action, &format!("Analyzed disk at {}", path), args, user_confirmed);
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    let total_gb = (res.total_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
                    Ok(ActionExecutionOutcome::Success {
                        message: format!(
                            "Сканирование завершено: найдено {} файлов ({:.2} ГБ). Топ потребителей подготовлен.",
                            res.total_files, total_gb
                        ),
                        data: Some(val),
                    })
                }
                Err(e) => {
                    AUDIT.record(tier, action, &format!("Denied/failed analyze_disk: {}", e), args, user_confirmed);
                    Ok(denied("DISK_ANALYSIS_DENIED", e))
                }
            }
        }

        "jarvis_find_duplicates" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let min_size_mb = args.get("min_size_mb").and_then(|v| v.as_u64()).unwrap_or(5);
            match super::sysforge_tools::find_duplicates_scoped_cancellable(&FS_SCOPES, path, min_size_mb, cancel_flag) {
                Ok(res) => {
                    AUDIT.record(tier, action, &format!("Scanned duplicates in {}", path), args, user_confirmed);
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    let wasted_mb = (res.total_wasted_bytes as f64) / (1024.0 * 1024.0);
                    Ok(ActionExecutionOutcome::Success {
                        message: format!(
                            "Поиск дубликатов завершен: {} групп, потрачено впустую {:.1} МБ дискового пространства.",
                            res.groups.len(),
                            wasted_mb
                        ),
                        data: Some(val),
                    })
                }
                Err(e) => {
                    AUDIT.record(tier, action, &format!("Denied/failed find_duplicates: {}", e), args, user_confirmed);
                    Ok(denied("DUPLICATE_SCAN_DENIED", e))
                }
            }
        }

        "jarvis_audit_startup" => match super::sysforge_tools::audit_startup() {
            Ok(res) => {
                AUDIT.record(tier, action, "Audited Windows startup items", args, user_confirmed);
                let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                Ok(ActionExecutionOutcome::Success {
                    message: format!(
                        "Аудит автозагрузки: {} активных, {} отключенных элементов.",
                        res.total_enabled, res.total_disabled
                    ),
                    data: Some(val),
                })
            }
            Err(e) => Ok(denied("STARTUP_AUDIT_FAILED", e)),
        },

        "jarvis_toggle_startup" => {
            let item_id = args.get("item_id").and_then(|v| v.as_str()).unwrap_or("");
            let enable = args.get("enable").and_then(|v| v.as_bool()).unwrap_or(true);
            match super::sysforge_tools::toggle_startup(item_id, enable) {
                Ok(_) => {
                    AUDIT.record(
                        tier,
                        action,
                        &format!("Toggled startup item '{}' to enable={}", item_id, enable),
                        args,
                        user_confirmed,
                    );
                    Ok(ActionExecutionOutcome::Success {
                        message: format!(
                            "Элемент автозагрузки '{}' {}",
                            item_id,
                            if enable { "включен" } else { "отключен" }
                        ),
                        data: Some(serde_json::json!({ "item_id": item_id, "enabled": enable })),
                    })
                }
                Err(e) => {
                    AUDIT.record(tier, action, &format!("toggle_startup failed: {}", e), args, user_confirmed);
                    Ok(denied("STARTUP_TOGGLE_FAILED", e))
                }
            }
        }

        "jarvis_optimize_processes" => {
            let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(true);
            match super::sysforge_tools::optimize_processes(dry_run) {
                Ok(res) => {
                    AUDIT.record(
                        tier,
                        action,
                        &format!("Process optimization (dry_run={}): {} candidates", dry_run, res.candidates.len()),
                        args,
                        user_confirmed,
                    );
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    let ram_mb = (res.total_ram_reclaimable_bytes as f64) / (1024.0 * 1024.0);
                    let msg = if dry_run {
                        format!(
                            "Превью оптимизации: найдено {} фоновых процессов, возможно освободить {:.1} МБ RAM.",
                            res.candidates.len(),
                            ram_mb
                        )
                    } else {
                        format!(
                            "Оптимизация выполнена: безопасно помещено в карантин и завершено {} процессов. Освобождено {:.1} МБ RAM.",
                            res.quarantined_count,
                            ram_mb
                        )
                    };
                    Ok(ActionExecutionOutcome::Success {
                        message: msg,
                        data: Some(val),
                    })
                }
                Err(e) => Ok(denied("OPTIMIZE_FAILED", e)),
            }
        }

        "jarvis_quarantine_process" => {
            let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let wait_secs = args.get("wait_seconds").and_then(|v| v.as_u64()).unwrap_or(5).min(30);
            match super::sysforge_tools::quarantine_and_terminate_process(pid, wait_secs) {
                Ok(msg) => {
                    AUDIT.record(
                        tier,
                        action,
                        &format!("Quarantined and terminated PID {}", pid),
                        args,
                        user_confirmed,
                    );
                    Ok(ActionExecutionOutcome::Success {
                        message: msg,
                        data: Some(serde_json::json!({ "pid": pid })),
                    })
                }
                Err(e) => {
                    AUDIT.record(tier, action, &format!("quarantine failed: {}", e), args, user_confirmed);
                    Ok(denied("QUARANTINE_FAILED", e))
                }
            }
        }

        "jarvis_recycle_file" | "delete_file" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
            match super::sysforge_tools::recycle_or_delete_file_scoped(&FS_SCOPES, path, permanent) {
                Ok(msg) => {
                    AUDIT.record(
                        tier,
                        action,
                        &format!("Recycled or deleted: {} (permanent={})", path, permanent),
                        args,
                        user_confirmed,
                    );
                    Ok(ActionExecutionOutcome::Success {
                        message: msg,
                        data: Some(serde_json::json!({ "path": path, "permanent": permanent })),
                    })
                }
                Err(e) => {
                    AUDIT.record(tier, action, &format!("recycle/delete denied: {}", e), args, user_confirmed);
                    Ok(denied("FILE_DELETE_DENIED", e))
                }
            }
        }

        // Validated, policy-checked, audited tools executed via Tauri UI/specialized handlers.
        "open_app"
        | "close_app"
        | "set_theme"
        | "set_background"
        | "discover_app"
        | "launch_registered_app"
        | "get_system_status"
        | "get_process_list"
        | "ping_host"
        | "traceroute_host"
        | "close_os_app"
        | "schedule_close_app"
        | "kill_process"
        | "lock_screen"
        | "load_skill"
        | "list_available_skills"
        | "propose_new_skill" => {
            AUDIT.record(
                tier,
                action,
                &format!("Approved and delegated validated tool '{}'", action),
                args,
                user_confirmed,
            );
            Ok(ActionExecutionOutcome::Success {
                message: format!("Инструмент '{}' проверен и разрешён", action),
                data: Some(serde_json::json!({
                    "delegate_to_ui": true,
                    "tool_id": action,
                    "approved": user_confirmed,
                })),
            })
        }

        // Fail-closed: NEVER return fake success for unknown/unimplemented actions.
        _ => {
            AUDIT.record(
                SecurityTier::T3,
                "unknown_action",
                &format!("DENIED unknown/unimplemented action: {}", action),
                args,
                false,
            );
            Ok(denied(
                "UNKNOWN_ACTION",
                format!("Действие '{}' отклонено (неизвестно или не имеет безопасного обработчика).", action),
            ))
        }
    }
}

pub fn execute_action_internal(
    action: String,
    args: serde_json::Value,
    confirmation_token: Option<String>,
    session_id: Option<String>,
    task_id: Option<String>,
    requested_by: Option<String>,
) -> Result<ActionExecutionOutcome, String> {
    let call = ToolCall {
        tool_id: action,
        arguments: args,
        call_id: uuid::Uuid::new_v4().to_string(),
        task_id: task_id.unwrap_or_else(|| "default-task".to_string()),
        session_id: session_id.unwrap_or_else(|| "default-session".to_string()),
        requested_by: requested_by.unwrap_or_else(|| "user".to_string()),
        contract_version: DEFAULT_CONTRACT_VERSION.to_string(),
    };
    let result = execute_pipeline(call, confirmation_token, None);
    Ok(tool_result_to_outcome(result))
}

fn tool_result_to_outcome(res: ToolResult) -> ActionExecutionOutcome {
    match res.status {
        ToolResultStatus::Success => ActionExecutionOutcome::Success {
            message: res.message.unwrap_or_else(|| "Выполнено".into()),
            data: res.data,
        },
        ToolResultStatus::ConfirmationRequired => {
            if let Some(conf_val) = res.data.and_then(|d| d.get("confirmation").cloned()) {
                if let Ok(confirmation) = serde_json::from_value::<PendingConfirmation>(conf_val) {
                    return ActionExecutionOutcome::ConfirmationRequired { confirmation };
                }
            }
            denied("APPROVAL_REQUIRED", res.message.unwrap_or_else(|| "Требуется подтверждение".into()))
        }
        ToolResultStatus::Denied
        | ToolResultStatus::ValidationError
        | ToolResultStatus::Timeout
        | ToolResultStatus::Cancelled
        | ToolResultStatus::Failed => ActionExecutionOutcome::Denied {
            reason: res.message.unwrap_or_else(|| "Действие отклонено".into()),
            code: res.error.map(|e| e.code.as_str().to_string()),
        },
    }
}

#[tauri::command]
pub async fn agent_execute_tool_call(
    call: ToolCall,
    confirmation_token: Option<String>,
) -> Result<ToolResult, String> {
    let call_id = call.call_id.clone();
    let flag = register_cancellation(&call_id);
    let result = execute_pipeline_async(call, confirmation_token, flag).await;
    finish_cancellation(&call_id);
    Ok(result)
}

#[tauri::command]
pub fn agent_get_audit_integrity_status() -> Result<AuditIntegrityStatus, String> {
    Ok(AUDIT.integrity_status())
}

#[tauri::command]
pub fn agent_cancel_execution(call_id: String) -> Result<bool, String> {
    Ok(cancel_execution(&call_id))
}

#[tauri::command]
pub async fn agent_execute_action(
    action: String,
    args: serde_json::Value,
    confirmation_token: Option<String>,
    session_id: Option<String>,
    task_id: Option<String>,
    requested_by: Option<String>,
) -> Result<ActionExecutionOutcome, String> {
    execute_action_internal(action, args, confirmation_token, session_id, task_id, requested_by)
}

/// Atomic confirm-and-execute endpoint.
/// Consumes the token once and executes the stored action/args directly without trusting
/// any replacement arguments from the frontend.
#[tauri::command]
pub async fn agent_confirm_action(token: String) -> Result<ConfirmStatus, String> {
    match GUARD.confirm_bound_token(&token) {
        Ok(ApprovalDecision::Approved(conf)) => {
            let outcome = execute_verified_action(conf.tier, &conf.action, &conf.args, true)?;
            let message = match &outcome {
                ActionExecutionOutcome::Success { message, .. } => message.clone(),
                ActionExecutionOutcome::Denied { reason, .. } => reason.clone(),
                ActionExecutionOutcome::ConfirmationRequired { confirmation } => {
                    confirmation.description.clone()
                }
            };
            Ok(ConfirmStatus {
                fully_approved: true,
                message,
                confirmation: Some(conf),
                outcome: Some(outcome),
            })
        }
        Ok(ApprovalDecision::NeedsSecondConfirmation(conf)) => Ok(ConfirmStatus {
            fully_approved: false,
            message: "Требуется повторное подтверждение (T3 двойная защита)".into(),
            confirmation: Some(conf),
            outcome: None,
        }),
        Err(err) => Err(format!("{}: {}", err.code(), err)),
    }
}

#[tauri::command]
pub fn agent_cancel_action(token: String) -> Result<(), String> {
    GUARD.cancel(&token);
    Ok(())
}

#[tauri::command]
pub fn agent_grant_fs_scope(
    path: String,
    permissions: Vec<FsPermission>,
    recursive: Option<bool>,
    label: Option<String>,
) -> Result<FsScopeGrant, String> {
    let grant = FS_SCOPES.grant_scope(&path, permissions, recursive.unwrap_or(true), label)?;
    AUDIT.record(
        SecurityTier::T2,
        "fs_scope_granted",
        &format!("Granted fs scope '{}' perms={:?} recursive={}", grant.path, grant.permissions, grant.recursive),
        &serde_json::json!({ "id": grant.id, "path": grant.path, "permissions": grant.permissions }),
        true,
    );
    Ok(grant)
}

#[tauri::command]
pub fn agent_revoke_fs_scope(scope_id: String) -> Result<bool, String> {
    let revoked = FS_SCOPES.revoke_scope(&scope_id)?;
    AUDIT.record(
        SecurityTier::T1,
        "fs_scope_revoked",
        &format!("Revoked fs scope {} (found={})", scope_id, revoked),
        &serde_json::json!({ "scope_id": scope_id, "revoked": revoked }),
        false,
    );
    Ok(revoked)
}

#[tauri::command]
pub fn agent_list_fs_scopes() -> Result<Vec<FsScopeGrant>, String> {
    FS_SCOPES.list_scopes()
}

#[tauri::command]
pub fn agent_get_audit_log(limit: usize) -> Result<Vec<AuditEntry>, String> {
    Ok(AUDIT.get_recent_entries(limit))
}

#[tauri::command]
pub fn agent_verify_audit_integrity() -> Result<bool, String> {
    Ok(AUDIT.verify_integrity())
}

#[tauri::command]
pub fn agent_get_whitelisted_apps() -> Result<Vec<super::app_launcher::WhitelistApp>, String> {
    Ok(LAUNCHER.list_apps())
}

#[tauri::command]
pub fn agent_list_mcp_tools() -> Result<Vec<super::mcp::McpToolDefinition>, String> {
    Ok(MCP.get_available_tools())
}

#[tauri::command]
pub fn agent_register_mcp_server(config: super::mcp::McpServerConfig) -> Result<(), String> {
    MCP.register_server(config);
    Ok(())
}

#[tauri::command]
pub fn agent_analyze_disk(path: Option<String>, depth: Option<usize>) -> Result<super::sysforge_tools::DiskAnalysisResult, String> {
    let p = path.ok_or_else(|| "FS_SCOPE_INVALID_PATH: путь должен быть явно указан".to_string())?;
    let d = depth.unwrap_or(2).min(8);
    super::sysforge_tools::analyze_disk_scoped(&FS_SCOPES, &p, d)
}

#[tauri::command]
pub fn agent_find_duplicates(path: Option<String>, min_size_mb: Option<u64>) -> Result<super::sysforge_tools::DuplicateScanResult, String> {
    let p = path.ok_or_else(|| "FS_SCOPE_INVALID_PATH: путь должен быть явно указан".to_string())?;
    let min = min_size_mb.unwrap_or(5);
    super::sysforge_tools::find_duplicates_scoped(&FS_SCOPES, &p, min)
}

#[tauri::command]
pub fn agent_audit_startup() -> Result<super::sysforge_tools::StartupAuditResult, String> {
    super::sysforge_tools::audit_startup()
}

#[tauri::command]
pub fn agent_toggle_startup(item_id: String, enable: bool, confirmation_token: Option<String>) -> Result<ActionExecutionOutcome, String> {
    execute_action_internal(
        "jarvis_toggle_startup".into(),
        serde_json::json!({ "item_id": item_id, "enable": enable }),
        confirmation_token,
        None,
        None,
        None,
    )
}

#[tauri::command]
pub fn agent_optimize_processes(dry_run: Option<bool>, confirmation_token: Option<String>) -> Result<ActionExecutionOutcome, String> {
    execute_action_internal(
        "jarvis_optimize_processes".into(),
        serde_json::json!({ "dry_run": dry_run.unwrap_or(true) }),
        confirmation_token,
        None,
        None,
        None,
    )
}

#[tauri::command]
pub fn agent_quarantine_process(pid: u32, wait_seconds: Option<u64>, confirmation_token: Option<String>) -> Result<ActionExecutionOutcome, String> {
    execute_action_internal(
        "jarvis_quarantine_process".into(),
        serde_json::json!({ "pid": pid, "wait_seconds": wait_seconds.unwrap_or(5) }),
        confirmation_token,
        None,
        None,
        None,
    )
}

#[tauri::command]
pub fn agent_recycle_file(path: String, permanent: Option<bool>, confirmation_token: Option<String>) -> Result<ActionExecutionOutcome, String> {
    execute_action_internal(
        "jarvis_recycle_file".into(),
        serde_json::json!({ "path": path, "permanent": permanent.unwrap_or(false) }),
        confirmation_token,
        None,
        None,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unknown_action_fails_closed_without_fake_success() {
        let outcome = execute_action_internal(
            "nonexistent_magic_tool".into(),
            serde_json::json!({ "foo": "bar" }),
            None,
            None,
            None,
            None,
        )
        .unwrap();

        match outcome {
            ActionExecutionOutcome::Denied { code, .. } => {
                assert_eq!(code.as_deref(), Some("UNKNOWN_TOOL"));
            }
            other => panic!("expected Denied for unknown action, got {:?}", other),
        }
    }

    #[test]
    fn test_unscoped_file_operation_denied_even_with_args() {
        let outcome = execute_action_internal(
            "jarvis_analyze_disk".into(),
            serde_json::json!({ "path": "C:\\NonExistentScopePath_12345" }),
            None,
            None,
            None,
            None,
        )
        .unwrap();

        assert!(matches!(outcome, ActionExecutionOutcome::Denied { .. }));
    }

    #[test]
    fn test_t3_requires_double_confirmation_and_rejects_replay() {
        let first_attempt = execute_action_internal(
            "jarvis_recycle_file".into(),
            serde_json::json!({ "path": "C:\\unlikely_file_xyz.tmp", "permanent": true }),
            None,
            Some("sess-test".into()),
            Some("task-test".into()),
            Some("user".into()),
        )
        .unwrap();

        let token = match first_attempt {
            ActionExecutionOutcome::ConfirmationRequired { confirmation } => {
                assert!(confirmation.requires_double);
                confirmation.token
            }
            other => panic!("expected ConfirmationRequired, got {:?}", other),
        };

        // 1st click keeps the SAME token and asks for 2nd click
        let second_attempt = execute_action_internal(
            "jarvis_recycle_file".into(),
            serde_json::json!({ "path": "C:\\unlikely_file_xyz.tmp", "permanent": true }),
            Some(token.clone()),
            Some("sess-test".into()),
            Some("task-test".into()),
            Some("user".into()),
        )
        .unwrap();
        match second_attempt {
            ActionExecutionOutcome::ConfirmationRequired { confirmation } => {
                assert_eq!(confirmation.token, token);
                assert!(confirmation.first_confirmed);
            }
            other => panic!("expected second ConfirmationRequired with same token, got {:?}", other),
        }

        // 2nd click consumes token and executes (fails honestly because file/scope missing)
        let final_attempt = execute_action_internal(
            "jarvis_recycle_file".into(),
            serde_json::json!({ "path": "C:\\unlikely_file_xyz.tmp", "permanent": true }),
            Some(token.clone()),
            Some("sess-test".into()),
            Some("task-test".into()),
            Some("user".into()),
        )
        .unwrap();
        assert!(matches!(final_attempt, ActionExecutionOutcome::Denied { .. }));

        // Replay after failed execution MUST be rejected as APPROVAL_REPLAY (no fallback!)
        let replay = execute_action_internal(
            "jarvis_recycle_file".into(),
            serde_json::json!({ "path": "C:\\unlikely_file_xyz.tmp", "permanent": true }),
            Some(token),
            Some("sess-test".into()),
            Some("task-test".into()),
            Some("user".into()),
        )
        .unwrap();
        match replay {
            ActionExecutionOutcome::Denied { code, .. } => {
                assert_eq!(code.as_deref(), Some("APPROVAL_REPLAY"));
            }
            other => panic!("expected APPROVAL_REPLAY on replay, got {:?}", other),
        }
    }
}
