use super::roles::{get_role_profile, RoleProfile, SubagentRoleId};
use crate::jarvis::agent::commands::AUDIT;
use crate::jarvis::agent::executor::execute_pipeline_with_registry;
use crate::jarvis::agent::guard::SecurityTier;
use crate::jarvis::brain::redaction::Redactor;
use crate::jarvis::tools::{
    ToolCall, ToolErrorCode, ToolRegistry, ToolResult, ToolResultStatus, TrustLevel,
    DEFAULT_CONTRACT_VERSION, TOOL_REGISTRY,
};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use uuid::Uuid;

pub const MAX_SUBAGENT_CONTEXT_CHARS: usize = 4_000;
pub const MAX_GLOBAL_DELEGATION_DEPTH: u32 = 1;

static ACTIVE_SUBAGENT_TASKS: Lazy<Mutex<HashMap<String, Arc<AtomicBool>>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentToolSpec {
    pub tool_id: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentTaskRequest {
    pub parent_task_id: String,
    pub session_id: String,
    pub role_id: SubagentRoleId,
    pub goal: String,
    #[serde(default)]
    pub context_summary: String,
    #[serde(default)]
    pub requested_tools: Vec<SubagentToolSpec>,
    /// Parent task scopes. Effective scopes are the strict intersection with the role's scopes.
    #[serde(default)]
    pub parent_scopes: Option<Vec<String>>,
    #[serde(default)]
    pub max_tool_calls: Option<usize>,
    #[serde(default)]
    pub timeout_ms: Option<u64>,
    #[serde(default)]
    pub delegation_depth: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentStatus {
    Completed,
    Partial,
    NeedsApproval,
    Denied,
    Cancelled,
    TimedOut,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentReport {
    pub task_id: String,
    pub parent_task_id: String,
    pub role_id: SubagentRoleId,
    pub goal: String,
    pub status: SubagentStatus,
    pub used_tools: Vec<String>,
    pub tool_results: Vec<ToolResult>,
    pub summary: String,
    pub facts: Vec<String>,
    pub uncertainties: Vec<String>,
    pub errors: Vec<String>,
    pub artifacts: Vec<String>,
    pub trust_level: TrustLevel,
    pub sanitized_context_len: usize,
    pub duration_ms: u64,
}

pub fn register_subagent_cancel(task_id: &str) -> Arc<AtomicBool> {
    let flag = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = ACTIVE_SUBAGENT_TASKS.lock() {
        map.insert(task_id.to_string(), flag.clone());
    }
    flag
}

pub fn cancel_subagent_task(task_id: &str) -> bool {
    if let Ok(map) = ACTIVE_SUBAGENT_TASKS.lock() {
        if let Some(flag) = map.get(task_id) {
            flag.store(true, Ordering::SeqCst);
            return true;
        }
    }
    false
}

pub fn finish_subagent_cancel(task_id: &str) {
    if let Ok(mut map) = ACTIVE_SUBAGENT_TASKS.lock() {
        map.remove(task_id);
    }
}

fn effective_scopes(role: &RoleProfile, parent_scopes: Option<&[String]>) -> HashSet<String> {
    let role_set: HashSet<String> = role.allowed_scopes.iter().cloned().collect();
    match parent_scopes {
        Some(parent) => {
            let parent_set: HashSet<String> = parent.iter().cloned().collect();
            role_set.intersection(&parent_set).cloned().collect()
        }
        None => role_set,
    }
}

fn sanitize_context(text: &str) -> String {
    let redacted = Redactor::sanitize(text);
    redacted.chars().take(MAX_SUBAGENT_CONTEXT_CHARS).collect()
}

pub fn run_subagent_task_with_registry(
    registry: &ToolRegistry,
    request: SubagentTaskRequest,
    cancel_flag: Arc<AtomicBool>,
) -> SubagentReport {
    let start = Instant::now();
    let task_id = Uuid::new_v4().to_string();
    let role = get_role_profile(request.role_id);
    let sanitized_ctx = sanitize_context(&request.context_summary);
    let scopes = effective_scopes(&role, request.parent_scopes.as_deref());
    let max_calls = request
        .max_tool_calls
        .map(|m| m.min(role.max_tool_calls))
        .unwrap_or(role.max_tool_calls);
    let timeout_ms = request
        .timeout_ms
        .map(|t| t.min(role.timeout_ms))
        .unwrap_or(role.timeout_ms);

    let mut used_tools = Vec::new();
    let mut tool_results = Vec::new();
    let mut facts = Vec::new();
    let mut uncertainties = Vec::new();
    let mut errors = Vec::new();

    if request.goal.trim().is_empty() {
        return SubagentReport {
            task_id,
            parent_task_id: request.parent_task_id,
            role_id: request.role_id,
            goal: request.goal,
            status: SubagentStatus::Failed,
            used_tools,
            tool_results,
            summary: "Цель подзадачи не указана.".into(),
            facts,
            uncertainties,
            errors: vec!["EMPTY_GOAL: цель подзадачи пуста".into()],
            artifacts: vec![],
            trust_level: TrustLevel::UntrustedData,
            sanitized_context_len: sanitized_ctx.len(),
            duration_ms: start.elapsed().as_millis() as u64,
        };
    }

    // Enforce bounded delegation depth: subagents cannot recursively spawn subagents.
    if request.delegation_depth > MAX_GLOBAL_DELEGATION_DEPTH {
        errors.push(format!(
            "DELEGATION_DEPTH_EXCEEDED: глубина {} превышает лимит {}",
            request.delegation_depth, MAX_GLOBAL_DELEGATION_DEPTH
        ));
        AUDIT.record(
            SecurityTier::T2,
            "subagent_depth_denied",
            &format!("Denied delegation for role {:?} at depth {}", request.role_id, request.delegation_depth),
            &serde_json::json!({ "parent_task_id": request.parent_task_id }),
            false,
        );
        return SubagentReport {
            task_id,
            parent_task_id: request.parent_task_id,
            role_id: request.role_id,
            goal: request.goal,
            status: SubagentStatus::Denied,
            used_tools,
            tool_results,
            summary: "Делегирование отклонено: превышена максимальная глубина.".into(),
            facts,
            uncertainties,
            errors,
            artifacts: vec![],
            trust_level: TrustLevel::UntrustedData,
            sanitized_context_len: sanitized_ctx.len(),
            duration_ms: start.elapsed().as_millis() as u64,
        };
    }

    AUDIT.record(
        SecurityTier::T0,
        "subagent_started",
        &format!("Subagent '{}' started for task '{}'", role.role_id.as_str(), request.parent_task_id),
        &serde_json::json!({
            "role": role.role_id.as_str(),
            "tool_count": request.requested_tools.len(),
            "scopes": scopes.iter().collect::<Vec<_>>(),
        }),
        false,
    );

    let mut saw_approval_required = false;
    let mut saw_denied_or_error = false;
    let mut was_cancelled = false;
    let mut timed_out = false;

    for (idx, spec) in request.requested_tools.iter().enumerate() {
        if cancel_flag.load(Ordering::SeqCst) {
            was_cancelled = true;
            errors.push("CANCELLED: задача субагента отменена родителем".into());
            break;
        }
        if start.elapsed().as_millis() as u64 >= timeout_ms {
            timed_out = true;
            errors.push(format!("TIMEOUT: превышен бюджет времени субагента ({} мс)", timeout_ms));
            break;
        }
        if idx >= max_calls {
            uncertainties.push(format!("Достигнут лимит вызовов инструментов субагента ({max_calls})."));
            break;
        }

        // Strict allowlist check: role cannot invoke arbitrary tools.
        if !role.allowed_tools.iter().any(|t| t == &spec.tool_id) {
            saw_denied_or_error = true;
            errors.push(format!(
                "SUBAGENT_TOOL_FORBIDDEN: роль '{}' не имеет права вызывать '{}'",
                role.role_id.as_str(),
                spec.tool_id
            ));
            continue;
        }

        // Strict scope intersection check with parent task scopes.
        if let Some(def) = registry.get(&spec.tool_id) {
            let missing_scope = def
                .required_scopes
                .iter()
                .find(|req| !scopes.contains(req.as_str()));
            if let Some(missing) = missing_scope {
                saw_denied_or_error = true;
                errors.push(format!(
                    "SUBAGENT_SCOPE_DENIED: недостаточно scope '{}' для '{}'",
                    missing, spec.tool_id
                ));
                continue;
            }
        }

        // Even inside SystemAdministrator, non-dry-run optimize_processes requires approval (never self-approved).
        let call = ToolCall {
            tool_id: spec.tool_id.clone(),
            arguments: spec.arguments.clone(),
            call_id: format!("{task_id}-c{idx}"),
            task_id: task_id.clone(),
            session_id: request.session_id.clone(),
            requested_by: role.role_id.requester_id(),
            contract_version: DEFAULT_CONTRACT_VERSION.to_string(),
        };

        let result = execute_pipeline_with_registry(registry, call, None, Some(cancel_flag.clone()));
        used_tools.push(spec.tool_id.clone());

        match result.status {
            ToolResultStatus::Success => {
                if let Some(ref msg) = result.message {
                    facts.push(format!("[{}] {}", spec.tool_id, msg));
                }
            }
            ToolResultStatus::ConfirmationRequired => {
                saw_approval_required = true;
                uncertainties.push(format!(
                    "Инструмент '{}' требует подтверждения пользователя (субагент не может одобрить себя сам).",
                    spec.tool_id
                ));
            }
            ToolResultStatus::Cancelled => {
                was_cancelled = true;
                errors.push(format!("[{}] отменён", spec.tool_id));
            }
            _ => {
                saw_denied_or_error = true;
                let code = result
                    .error
                    .as_ref()
                    .map(|e| e.code.as_str())
                    .unwrap_or("ERROR");
                let msg = result.message.clone().unwrap_or_else(|| "ошибка выполнения".into());
                errors.push(format!("[{}:{}] {}", spec.tool_id, code, msg));
            }
        }

        let is_unknown = result
            .error
            .as_ref()
            .map(|e| e.code == ToolErrorCode::UnknownTool)
            .unwrap_or(false);
        if is_unknown {
            saw_denied_or_error = true;
        }
        tool_results.push(result);
    }

    let status = if was_cancelled {
        SubagentStatus::Cancelled
    } else if timed_out {
        SubagentStatus::TimedOut
    } else if saw_approval_required {
        SubagentStatus::NeedsApproval
    } else if saw_denied_or_error && facts.is_empty() {
        SubagentStatus::Denied
    } else if saw_denied_or_error {
        SubagentStatus::Partial
    } else {
        SubagentStatus::Completed
    };

    let summary = format!(
        "Роль '{}': статус {:?}, инструментов: {}, фактов: {}, ошибок: {}.",
        role.role_id.as_str(),
        status,
        used_tools.len(),
        facts.len(),
        errors.len()
    );

    AUDIT.record(
        SecurityTier::T0,
        "subagent_finished",
        &summary,
        &serde_json::json!({ "task_id": task_id, "status": status }),
        false,
    );

    SubagentReport {
        task_id,
        parent_task_id: request.parent_task_id,
        role_id: request.role_id,
        goal: request.goal,
        status,
        used_tools,
        tool_results,
        summary,
        facts,
        uncertainties,
        errors,
        artifacts: vec![],
        trust_level: TrustLevel::UntrustedData,
        sanitized_context_len: sanitized_ctx.len(),
        duration_ms: start.elapsed().as_millis() as u64,
    }
}

pub fn run_subagent_task(request: SubagentTaskRequest) -> SubagentReport {
    let cancel_key = request.parent_task_id.clone();
    let flag = register_subagent_cancel(&cancel_key);
    let report = run_subagent_task_with_registry(&TOOL_REGISTRY, request, flag);
    finish_subagent_cancel(&cancel_key);
    report
}

/// Detect contradictory statuses/outcomes across multiple subagent reports so the main Agent Core
/// explicitly surfaces disagreements instead of hiding them.
pub fn detect_conflicts(reports: &[SubagentReport]) -> Vec<String> {
    let mut conflicts = Vec::new();
    let mut by_goal: HashMap<String, Vec<&SubagentReport>> = HashMap::new();
    for r in reports {
        by_goal.entry(r.goal.trim().to_lowercase()).or_default().push(r);
    }

    for (goal, group) in by_goal {
        if group.len() < 2 {
            continue;
        }
        let has_completed = group.iter().any(|r| r.status == SubagentStatus::Completed);
        let has_failed_or_denied = group
            .iter()
            .any(|r| matches!(r.status, SubagentStatus::Denied | SubagentStatus::Failed | SubagentStatus::TimedOut));
        if has_completed && has_failed_or_denied {
            conflicts.push(format!(
                "Противоречие по цели '{}': часть субагентов завершила успешно, часть получила отказ/ошибку.",
                goal
            ));
        }
    }

    conflicts
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_role_allowlist_and_parent_scope_intersection() {
        let reg = ToolRegistry::with_builtins();
        let req = SubagentTaskRequest {
            parent_task_id: "p1".into(),
            session_id: "s1".into(),
            role_id: SubagentRoleId::Researcher,
            goal: "Проверить статус".into(),
            context_summary: "Секрет sk-abcdef12345678901234567890".into(),
            requested_tools: vec![
                // Allowed
                SubagentToolSpec { tool_id: "list_available_skills".into(), arguments: json!({}) },
                // Forbidden for Researcher
                SubagentToolSpec { tool_id: "kill_process".into(), arguments: json!({"pid": 1234}) },
            ],
            parent_scopes: Some(vec!["skills:read".into()]),
            max_tool_calls: None,
            timeout_ms: None,
            delegation_depth: 0,
        };
        let report = run_subagent_task_with_registry(&reg, req, Arc::new(AtomicBool::new(false)));
        assert_eq!(report.status, SubagentStatus::Partial);
        assert_eq!(report.used_tools, vec!["list_available_skills"]);
        assert!(report.errors.iter().any(|e| e.contains("SUBAGENT_TOOL_FORBIDDEN")));
        assert_eq!(report.trust_level, TrustLevel::UntrustedData);
    }

    #[test]
    fn test_subagent_cannot_self_approve_or_exceed_depth() {
        let reg = ToolRegistry::with_builtins();
        // non-dry-run optimize_processes is R3/T3 -> must stop at NeedsApproval
        let req = SubagentTaskRequest {
            parent_task_id: "p2".into(),
            session_id: "s1".into(),
            role_id: SubagentRoleId::SystemAdministrator,
            goal: "Оптимизировать процессы".into(),
            context_summary: String::new(),
            requested_tools: vec![SubagentToolSpec {
                tool_id: "jarvis_optimize_processes".into(),
                arguments: json!({ "dry_run": false }),
            }],
            parent_scopes: None,
            max_tool_calls: None,
            timeout_ms: None,
            delegation_depth: 0,
        };
        let report = run_subagent_task_with_registry(&reg, req, Arc::new(AtomicBool::new(false)));
        assert_eq!(report.status, SubagentStatus::NeedsApproval);

        // Excessive delegation depth denied
        let deep = SubagentTaskRequest {
            parent_task_id: "p3".into(),
            session_id: "s1".into(),
            role_id: SubagentRoleId::Researcher,
            goal: "Глубокое делегирование".into(),
            context_summary: String::new(),
            requested_tools: vec![],
            parent_scopes: None,
            max_tool_calls: None,
            timeout_ms: None,
            delegation_depth: 5,
        };
        assert_eq!(
            run_subagent_task_with_registry(&reg, deep, Arc::new(AtomicBool::new(false))).status,
            SubagentStatus::Denied
        );
    }

    #[test]
    fn test_parent_cancellation_and_conflict_detection() {
        let reg = ToolRegistry::with_builtins();
        let flag = Arc::new(AtomicBool::new(true));
        let req = SubagentTaskRequest {
            parent_task_id: "p4".into(),
            session_id: "s1".into(),
            role_id: SubagentRoleId::Researcher,
            goal: "Отменяемая задача".into(),
            context_summary: String::new(),
            requested_tools: vec![SubagentToolSpec { tool_id: "list_available_skills".into(), arguments: json!({}) }],
            parent_scopes: None,
            max_tool_calls: None,
            timeout_ms: None,
            delegation_depth: 0,
        };
        let cancelled = run_subagent_task_with_registry(&reg, req, flag);
        assert_eq!(cancelled.status, SubagentStatus::Cancelled);

        let r_ok = SubagentReport {
            task_id: "1".into(),
            parent_task_id: "p".into(),
            role_id: SubagentRoleId::Researcher,
            goal: "Check".into(),
            status: SubagentStatus::Completed,
            used_tools: vec![],
            tool_results: vec![],
            summary: String::new(),
            facts: vec![],
            uncertainties: vec![],
            errors: vec![],
            artifacts: vec![],
            trust_level: TrustLevel::UntrustedData,
            sanitized_context_len: 0,
            duration_ms: 0,
        };
        let r_fail = SubagentReport { status: SubagentStatus::Denied, task_id: "2".into(), ..r_ok.clone() };
        assert_eq!(detect_conflicts(&[r_ok, r_fail]).len(), 1);
    }
}
