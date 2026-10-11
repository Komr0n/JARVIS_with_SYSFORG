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
        "open_app" | "launch_app" | "open_system_app" => {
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

        "jarvis_analyze_disk" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("C:\\");
            let depth = args.get("depth").and_then(|v| v.as_u64()).unwrap_or(2) as usize;
            match super::sysforge_tools::analyze_disk(path, depth) {
                Ok(res) => {
                    AUDIT.record(tier, &action, &format!("Analyzed disk at {}", path), &args, false);
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    let total_gb = (res.total_bytes as f64) / (1024.0 * 1024.0 * 1024.0);
                    Ok(ActionExecutionOutcome::Success {
                        message: format!("Сканирование завершено: найдено {} файлов ({:.2} ГБ). Топ потребителей подготовлен.", res.total_files, total_gb),
                        data: Some(val),
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        "jarvis_find_duplicates" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("C:\\Users");
            let min_size_mb = args.get("min_size_mb").and_then(|v| v.as_u64()).unwrap_or(5);
            match super::sysforge_tools::find_duplicates(path, min_size_mb) {
                Ok(res) => {
                    AUDIT.record(tier, &action, &format!("Scanned duplicates in {}", path), &args, false);
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    let wasted_mb = (res.total_wasted_bytes as f64) / (1024.0 * 1024.0);
                    Ok(ActionExecutionOutcome::Success {
                        message: format!("Поиск дубликатов завершен: {} групп, потрачено впустую {:.1} МБ дискового пространства.", res.groups.len(), wasted_mb),
                        data: Some(val),
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        "jarvis_audit_startup" => {
            match super::sysforge_tools::audit_startup() {
                Ok(res) => {
                    AUDIT.record(tier, &action, "Audited Windows startup items", &args, false);
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    Ok(ActionExecutionOutcome::Success {
                        message: format!("Аудит автозагрузки: {} активных, {} отключенных элементов.", res.total_enabled, res.total_disabled),
                        data: Some(val),
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        "jarvis_toggle_startup" => {
            let item_id = args.get("item_id").and_then(|v| v.as_str()).unwrap_or("");
            let enable = args.get("enable").and_then(|v| v.as_bool()).unwrap_or(true);
            match super::sysforge_tools::toggle_startup(item_id, enable) {
                Ok(_) => {
                    AUDIT.record(
                        tier,
                        &action,
                        &format!("Toggled startup item '{}' to enable={}", item_id, enable),
                        &args,
                        confirmation_token.is_some(),
                    );
                    Ok(ActionExecutionOutcome::Success {
                        message: format!("Элемент автозагрузки '{}' {}", item_id, if enable { "включен" } else { "отключен" }),
                        data: Some(serde_json::json!({ "item_id": item_id, "enabled": enable })),
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        "jarvis_optimize_processes" => {
            let dry_run = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(true);
            match super::sysforge_tools::optimize_processes(dry_run) {
                Ok(res) => {
                    AUDIT.record(
                        tier,
                        &action,
                        &format!("Process optimization (dry_run={}): {} candidates", dry_run, res.candidates.len()),
                        &args,
                        confirmation_token.is_some(),
                    );
                    let val = serde_json::to_value(&res).map_err(|e| e.to_string())?;
                    let ram_mb = (res.total_ram_reclaimable_bytes as f64) / (1024.0 * 1024.0);
                    let msg = if dry_run {
                        format!("Превью оптимизации: найдено {} фоновых процессов, возможно освободить {:.1} МБ RAM.", res.candidates.len(), ram_mb)
                    } else {
                        format!("Оптимизация выполнена: безопасно помещено в карантин и завершено {} процессов. Освобождено {:.1} МБ RAM.", res.quarantined_count, ram_mb)
                    };
                    Ok(ActionExecutionOutcome::Success {
                        message: msg,
                        data: Some(val),
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        "jarvis_quarantine_process" => {
            let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let wait_secs = args.get("wait_seconds").and_then(|v| v.as_u64()).unwrap_or(5);
            match super::sysforge_tools::quarantine_and_terminate_process(pid, wait_secs) {
                Ok(msg) => {
                    AUDIT.record(
                        tier,
                        &action,
                        &format!("Quarantined and terminated PID {}", pid),
                        &args,
                        confirmation_token.is_some(),
                    );
                    Ok(ActionExecutionOutcome::Success {
                        message: msg,
                        data: Some(serde_json::json!({ "pid": pid })),
                    })
                }
                Err(e) => Ok(ActionExecutionOutcome::Denied { reason: e }),
            }
        }

        "jarvis_recycle_file" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let permanent = args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false);
            match super::sysforge_tools::recycle_or_delete_file(path, permanent) {
                Ok(msg) => {
                    AUDIT.record(
                        tier,
                        &action,
                        &format!("Recycled or deleted: {} (permanent={})", path, permanent),
                        &args,
                        confirmation_token.is_some(),
                    );
                    Ok(ActionExecutionOutcome::Success {
                        message: msg,
                        data: Some(serde_json::json!({ "path": path, "permanent": permanent })),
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

#[tauri::command]
pub fn agent_analyze_disk(path: Option<String>, depth: Option<usize>) -> Result<super::sysforge_tools::DiskAnalysisResult, String> {
    let p = path.unwrap_or_else(|| "C:\\".to_string());
    let d = depth.unwrap_or(2);
    super::sysforge_tools::analyze_disk(&p, d)
}

#[tauri::command]
pub fn agent_find_duplicates(path: Option<String>, min_size_mb: Option<u64>) -> Result<super::sysforge_tools::DuplicateScanResult, String> {
    let p = path.unwrap_or_else(|| "C:\\Users".to_string());
    let min = min_size_mb.unwrap_or(5);
    super::sysforge_tools::find_duplicates(&p, min)
}

#[tauri::command]
pub fn agent_audit_startup() -> Result<super::sysforge_tools::StartupAuditResult, String> {
    super::sysforge_tools::audit_startup()
}

#[tauri::command]
pub fn agent_toggle_startup(item_id: String, enable: bool) -> Result<(), String> {
    super::sysforge_tools::toggle_startup(&item_id, enable)
}

#[tauri::command]
pub fn agent_optimize_processes(dry_run: Option<bool>) -> Result<super::sysforge_tools::ProcessOptimizationResult, String> {
    super::sysforge_tools::optimize_processes(dry_run.unwrap_or(true))
}

#[tauri::command]
pub fn agent_quarantine_process(pid: u32, wait_seconds: Option<u64>) -> Result<String, String> {
    super::sysforge_tools::quarantine_and_terminate_process(pid, wait_seconds.unwrap_or(5))
}

#[tauri::command]
pub fn agent_recycle_file(path: String, permanent: Option<bool>) -> Result<String, String> {
    super::sysforge_tools::recycle_or_delete_file(&path, permanent.unwrap_or(false))
}

