use super::app_launcher::AppLauncher;
use super::audit::{AuditEntry, AuditLedger};
use super::guard::{PendingConfirmation, SecurityGuard, SecurityTier};
use super::mcp::McpManager;
use super::terminal_guard::TerminalGuard;
use crate::jarvis::platform::{get_platform, PlatformApi};

use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};

static AUDIT: Lazy<AuditLedger> = Lazy::new(|| AuditLedger::new());
static GUARD: Lazy<SecurityGuard> = Lazy::new(|| SecurityGuard::new());
static LAUNCHER: Lazy<AppLauncher> = Lazy::new(|| AppLauncher::with_defaults());
static MCP: Lazy<McpManager> = Lazy::new(|| McpManager::new());
static PLATFORM: Lazy<Box<dyn PlatformApi>> = Lazy::new(|| get_platform());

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
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConfirmStatus {
    pub fully_approved: bool,
    pub message: String,
}

#[tauri::command]
pub async fn agent_execute_action(
    action: String,
    args: serde_json::Value,
    confirmation_token: Option<String>,
) -> Result<ActionExecutionOutcome, String> {
    let tier = SecurityGuard::classify_action(&action, &args);

    // Enforce permission guard for T2 and T3 actions
    let is_confirmed = match tier {
        SecurityTier::T0 | SecurityTier::T1 => true,
        SecurityTier::T2 | SecurityTier::T3 => {
            if let Some(ref tok) = confirmation_token {
                // Verify token state
                match GUARD.confirm(tok) {
                    Ok(true) => true,
                    Ok(false) => {
                        return Ok(ActionExecutionOutcome::ConfirmationRequired {
                            confirmation: GUARD.request_confirmation(
                                tier,
                                &action,
                                &format!("Двойное подтверждение для опасного действия '{}'", action),
                                &args,
                            ),
                        });
                    }
                    Err(e) => return Ok(ActionExecutionOutcome::Denied { reason: e }),
                }
            } else {
                // No token provided yet: issue request for physical click
                let description = match tier {
                    SecurityTier::T3 => format!("КРИТИЧЕСКОЕ ДЕЙСТВИЕ (T3): '{}' требует двойного подтверждения", action),
                    _ => format!("Действие с изменением системы (T2): '{}' требует подтверждения кликом", action),
                };
                let pending = GUARD.request_confirmation(tier, &action, &description, &args);
                return Ok(ActionExecutionOutcome::ConfirmationRequired {
                    confirmation: pending,
                });
            }
        }
    };

    if !is_confirmed {
        return Ok(ActionExecutionOutcome::Denied {
            reason: "Действие отклонено: не получено подтверждение кликом".into(),
        });
    }

    // Process specific action through security filters
    match action.as_str() {
        "open_app" | "launch_app" => {
            let app_query = args
                .get("app")
                .or_else(|| args.get("appId"))
                .and_then(|v| v.as_str())
                .unwrap_or("");

            if let Some(whitelisted) = LAUNCHER.resolve_app(app_query) {
                match PLATFORM.launch_app(&whitelisted.executable, &whitelisted.default_args) {
                    Ok(pid) => {
                        AUDIT.record(
                            tier,
                            &action,
                            &format!("Launched {} (PID {})", whitelisted.name, pid),
                            &args,
                            confirmation_token.is_some(),
                        );
                        Ok(ActionExecutionOutcome::Success {
                            message: format!("Приложение '{}' запущено (PID {})", whitelisted.name, pid),
                            data: Some(serde_json::json!({ "pid": pid, "app": whitelisted.name })),
                        })
                    }
                    Err(e) => Ok(ActionExecutionOutcome::Denied {
                        reason: format!("Не удалось запустить приложение: {}", e),
                    }),
                }
            } else {
                Ok(ActionExecutionOutcome::Denied {
                    reason: format!(
                        "Приложение '{}' отсутствует в белом списке разрешенных программ jarvis-apps.json",
                        app_query
                    ),
                })
            }
        }

        "run_shell" | "terminal_exec" => {
            let cmd = args
                .get("command")
                .and_then(|v| v.as_str())
                .unwrap_or("");

            // Validate through terminal guard
            if let Err(blocked_err) = TerminalGuard::validate_command(cmd) {
                AUDIT.record(
                    SecurityTier::T3,
                    "blocked_shell",
                    &format!("BLOCKED: {}", cmd),
                    &args,
                    false,
                );
                return Ok(ActionExecutionOutcome::Denied {
                    reason: blocked_err,
                });
            }

            AUDIT.record(
                tier,
                &action,
                &format!("Executed shell command: {}", cmd),
                &args,
                confirmation_token.is_some(),
            );

            Ok(ActionExecutionOutcome::Success {
                message: format!("Команда '{}' одобрена и отправлена в терминал", cmd),
                data: Some(serde_json::json!({ "command": cmd })),
            })
        }

        "open_url" => {
            let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
            match PLATFORM.open_url(url) {
                Ok(_) => {
                    AUDIT.record(tier, &action, &format!("Opened URL: {}", url), &args, false);
                    Ok(ActionExecutionOutcome::Success {
                        message: format!("Открыт адрес {}", url),
                        data: None,
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        _ => {
            // Generic tool dispatch
            AUDIT.record(
                tier,
                &action,
                &format!("Executed action: {}", action),
                &args,
                confirmation_token.is_some(),
            );
            Ok(ActionExecutionOutcome::Success {
                message: format!("Действие '{}' выполнено", action),
                data: Some(args),
            })
        }
    }
}

#[tauri::command]
pub fn agent_confirm_action(token: String) -> Result<ConfirmStatus, String> {
    match GUARD.confirm(&token) {
        Ok(true) => Ok(ConfirmStatus {
            fully_approved: true,
            message: "Действие подтверждено физическим кликом".into(),
        }),
        Ok(false) => Ok(ConfirmStatus {
            fully_approved: false,
            message: "Требуется повторное подтверждение (T3 двойная защита)".into(),
        }),
        Err(e) => Err(e),
    }
}

#[tauri::command]
pub fn agent_cancel_action(token: String) -> Result<(), String> {
    GUARD.cancel(&token);
    Ok(())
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

