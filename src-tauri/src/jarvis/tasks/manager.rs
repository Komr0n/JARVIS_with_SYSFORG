use crate::jarvis::agent::commands::AUDIT;
use crate::jarvis::agent::executor::execute_pipeline_with_registry;
use crate::jarvis::agent::guard::{hash_action_args, SecurityTier};
use crate::jarvis::tools::{
    ToolCall, ToolRegistry, ToolResultStatus, DEFAULT_CONTRACT_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const TASK_SCHEMA_VERSION: u32 = 1;
const MAX_RUN_HISTORY: usize = 30;
const MAX_TASKS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskState {
    Queued,
    Scheduled,
    Running,
    Waiting,
    Paused,
    Completed,
    Failed,
    Cancelled,
    NeedsApproval,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TaskSchedule {
    Immediate,
    Once { run_at_unix_secs: u64 },
    Interval { interval_secs: u64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRunRecord {
    pub started_at: u64,
    pub finished_at: u64,
    pub status: TaskState,
    pub message: String,
    pub side_effects: bool,
    pub audit_record_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundTask {
    pub id: String,
    pub name: String,
    pub tool_id: String,
    pub arguments: serde_json::Value,
    pub args_hash: String,
    pub schedule: TaskSchedule,
    pub allowed_scopes: Vec<String>,
    pub state: TaskState,
    pub current_step: u32,
    #[serde(default)]
    pub checkpoint: Option<String>,
    #[serde(default)]
    pub history: Vec<TaskRunRecord>,
    #[serde(default)]
    pub next_run_at: Option<u64>,
    pub created_at: u64,
    pub updated_at: u64,
    pub version: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateTaskInput {
    pub name: String,
    pub tool_id: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
    pub schedule: TaskSchedule,
    #[serde(default)]
    pub allowed_scopes: Vec<String>,
}

struct StoreState {
    tasks: HashMap<String, BackgroundTask>,
    cancel_flags: HashMap<String, Arc<AtomicBool>>,
    persist_path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct TaskManager {
    state: Arc<Mutex<StoreState>>,
}

impl Default for TaskManager {
    fn default() -> Self {
        Self::new()
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn compute_next_run(schedule: &TaskSchedule, now: u64) -> Option<u64> {
    match schedule {
        TaskSchedule::Immediate => Some(now),
        TaskSchedule::Once { run_at_unix_secs } => Some(*run_at_unix_secs),
        TaskSchedule::Interval { interval_secs } => Some(now + (*interval_secs).max(1)),
    }
}

fn save_if_configured(st: &StoreState) {
    if let Some(ref path) = st.persist_path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let list: Vec<&BackgroundTask> = st.tasks.values().collect();
        if let Ok(json) = serde_json::to_vec_pretty(&list) {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }
}

fn push_history(task: &mut BackgroundTask, record: TaskRunRecord) {
    task.history.push(record);
    if task.history.len() > MAX_RUN_HISTORY {
        let overflow = task.history.len() - MAX_RUN_HISTORY;
        task.history.drain(0..overflow);
    }
}

impl TaskManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(StoreState {
                tasks: HashMap::new(),
                cancel_flags: HashMap::new(),
                persist_path: None,
            })),
        }
    }

    pub fn with_file(path: PathBuf) -> Self {
        let mut tasks = HashMap::new();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(list) = serde_json::from_str::<Vec<BackgroundTask>>(&raw) {
                    for t in list {
                        tasks.insert(t.id.clone(), t);
                    }
                }
            }
        }
        Self {
            state: Arc::new(Mutex::new(StoreState {
                tasks,
                cancel_flags: HashMap::new(),
                persist_path: Some(path),
            })),
        }
    }

    pub fn create(&self, registry: &ToolRegistry, input: CreateTaskInput) -> Result<BackgroundTask, String> {
        let name = input.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 120 {
            return Err("TASK_INVALID_NAME: имя задачи должно быть от 1 до 120 символов".into());
        }
        let def = registry
            .get(&input.tool_id)
            .ok_or_else(|| format!("UNKNOWN_TOOL: инструмент '{}' не зарегистрирован", input.tool_id))?;

        // Check that caller provided all required scopes for this specific task (least privilege).
        let granted: HashSet<&str> = input.allowed_scopes.iter().map(|s| s.as_str()).collect();
        for req in &def.required_scopes {
            if !granted.contains(req.as_str()) {
                return Err(format!(
                    "TASK_SCOPE_MISSING: для инструмента '{}' требуется scope '{}'",
                    def.tool_id, req
                ));
            }
        }

        let mut st = self.state.lock().unwrap();
        if st.tasks.len() >= MAX_TASKS {
            return Err("TASK_LIMIT_EXCEEDED: достигнут лимит фоновых задач".into());
        }

        let ts = now_secs();
        let initial_state = match input.schedule {
            TaskSchedule::Immediate => TaskState::Queued,
            TaskSchedule::Once { .. } | TaskSchedule::Interval { .. } => TaskState::Scheduled,
        };
        let next_run_at = compute_next_run(&input.schedule, ts);
        let args_hash = hash_action_args(&input.arguments);

        let task = BackgroundTask {
            id: Uuid::new_v4().to_string(),
            name: name.clone(),
            tool_id: input.tool_id.clone(),
            arguments: input.arguments,
            args_hash,
            schedule: input.schedule,
            allowed_scopes: input.allowed_scopes,
            state: initial_state,
            current_step: 0,
            checkpoint: None,
            history: vec![],
            next_run_at,
            created_at: ts,
            updated_at: ts,
            version: TASK_SCHEMA_VERSION,
        };

        st.tasks.insert(task.id.clone(), task.clone());
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T1,
            "task_created",
            &format!("Created background task '{}' ({})", name, input.tool_id),
            &serde_json::json!({ "task_id": task.id, "tool_id": task.tool_id }),
            false,
        );
        Ok(task)
    }

    pub fn list(&self) -> Vec<BackgroundTask> {
        let st = self.state.lock().unwrap();
        let mut list: Vec<BackgroundTask> = st.tasks.values().cloned().collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        list
    }

    /// Return IDs whose schedule is due. The runner claims each task under the
    /// state lock before executing it, so a scheduler tick cannot start it twice.
    pub fn due_task_ids(&self, now: u64) -> Vec<String> {
        let st = self.state.lock().unwrap();
        st.tasks
            .values()
            .filter(|task| {
                matches!(task.state, TaskState::Queued | TaskState::Scheduled)
                    && task.next_run_at.map(|due| due <= now).unwrap_or(false)
            })
            .map(|task| task.id.clone())
            .collect()
    }

    pub fn pause(&self, task_id: &str) -> Result<BackgroundTask, String> {
        let mut st = self.state.lock().unwrap();
        let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
        if matches!(task.state, TaskState::Cancelled | TaskState::Completed) {
            return Err("TASK_TERMINAL_STATE: задачу нельзя поставить на паузу".into());
        }
        task.state = TaskState::Paused;
        task.updated_at = now_secs();
        let out = task.clone();
        save_if_configured(&st);
        AUDIT.record(SecurityTier::T1, "task_paused", &format!("Paused task {task_id}"), &serde_json::json!({ "id": task_id }), false);
        Ok(out)
    }

    pub fn resume(&self, task_id: &str) -> Result<BackgroundTask, String> {
        let mut st = self.state.lock().unwrap();
        let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
        if task.state != TaskState::Paused {
            return Err("TASK_NOT_PAUSED: возобновить можно только приостановленную задачу".into());
        }
        task.state = match task.schedule {
            TaskSchedule::Immediate => TaskState::Queued,
            TaskSchedule::Once { .. } | TaskSchedule::Interval { .. } => TaskState::Scheduled,
        };
        task.updated_at = now_secs();
        let out = task.clone();
        save_if_configured(&st);
        AUDIT.record(SecurityTier::T1, "task_resumed", &format!("Resumed task {task_id}"), &serde_json::json!({ "id": task_id }), false);
        Ok(out)
    }

    pub fn cancel(&self, task_id: &str) -> Result<BackgroundTask, String> {
        let mut st = self.state.lock().unwrap();
        if let Some(flag) = st.cancel_flags.get(task_id) {
            flag.store(true, Ordering::SeqCst);
        }
        let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
        task.state = TaskState::Cancelled;
        task.next_run_at = None;
        task.updated_at = now_secs();
        let out = task.clone();
        save_if_configured(&st);
        AUDIT.record(SecurityTier::T1, "task_cancelled", &format!("Cancelled task {task_id}"), &serde_json::json!({ "id": task_id }), false);
        Ok(out)
    }

    pub fn revoke_scopes(&self, task_id: &str) -> Result<BackgroundTask, String> {
        let mut st = self.state.lock().unwrap();
        let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
        task.allowed_scopes.clear();
        if !matches!(task.state, TaskState::Cancelled | TaskState::Completed) {
            task.state = TaskState::Paused;
        }
        task.updated_at = now_secs();
        let out = task.clone();
        save_if_configured(&st);
        AUDIT.record(SecurityTier::T2, "task_scopes_revoked", &format!("Revoked scopes for task {task_id}"), &serde_json::json!({ "id": task_id }), true);
        Ok(out)
    }

    /// Update task arguments: resets checkpoint and forces re-validation on next run.
    pub fn update_args(&self, task_id: &str, new_args: serde_json::Value) -> Result<BackgroundTask, String> {
        let mut st = self.state.lock().unwrap();
        let (out, changed) = {
            let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
            let new_hash = hash_action_args(&new_args);
            let changed = new_hash != task.args_hash;
            if changed {
                task.arguments = new_args;
                task.args_hash = new_hash;
                task.checkpoint = None;
                task.state = TaskState::NeedsApproval;
                task.updated_at = now_secs();
            }
            (task.clone(), changed)
        };
        if changed {
            save_if_configured(&st);
        }
        Ok(out)
    }

    /// Safe idempotent recovery after restart:
    /// - Read-only interrupted tasks return to `Queued`.
    /// - Side-effect interrupted tasks NEVER blindly retry: they move to `NeedsApproval`.
    pub fn recover_after_restart(&self, registry: &ToolRegistry) -> Result<usize, String> {
        let mut st = self.state.lock().unwrap();
        let mut recovered = 0usize;
        let ts = now_secs();

        for task in st.tasks.values_mut() {
            if task.state == TaskState::Running {
                let side_effects = registry
                    .get(&task.tool_id)
                    .map(|d| d.side_effects)
                    .unwrap_or(true);
                if side_effects {
                    task.state = TaskState::NeedsApproval;
                    push_history(
                        task,
                        TaskRunRecord {
                            started_at: task.updated_at,
                            finished_at: ts,
                            status: TaskState::NeedsApproval,
                            message: "Предыдущий запуск с side effects был прерван — повтор заблокирован до подтверждения.".into(),
                            side_effects: true,
                            audit_record_id: None,
                        },
                    );
                } else {
                    task.state = TaskState::Queued;
                    push_history(
                        task,
                        TaskRunRecord {
                            started_at: task.updated_at,
                            finished_at: ts,
                            status: TaskState::Queued,
                            message: "Read-only задача безопасно восстановлена в очередь.".into(),
                            side_effects: false,
                            audit_record_id: None,
                        },
                    );
                }
                task.updated_at = ts;
                recovered += 1;
            }
        }

        if recovered > 0 {
            save_if_configured(&st);
            AUDIT.record(
                SecurityTier::T1,
                "tasks_recovered",
                &format!("Recovered {recovered} interrupted background task(s)"),
                &serde_json::json!({ "recovered": recovered }),
                false,
            );
        }
        Ok(recovered)
    }

    /// Execute one task run through the unified Security Pipeline.
    /// Never bypasses permissions or reuses stale approvals for future sensitive runs.
    pub fn run_now(&self, registry: &ToolRegistry, task_id: &str) -> Result<BackgroundTask, String> {
        let (call, cancel_flag, started_at, tool_side_effects) = {
            let mut st = self.state.lock().unwrap();
            let (call, ts, tool_side_effects) = {
                let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
                if matches!(task.state, TaskState::Cancelled | TaskState::Paused) {
                    return Err(format!("TASK_NOT_RUNNABLE: состояние {:?} не позволяет запуск", task.state));
                }
                if task.state == TaskState::Running {
                    return Err("TASK_ALREADY_RUNNING".into());
                }
                let def = registry
                    .get(&task.tool_id)
                    .ok_or_else(|| format!("UNKNOWN_TOOL: '{}'", task.tool_id))?;
                let granted: HashSet<&str> = task.allowed_scopes.iter().map(|s| s.as_str()).collect();
                for req in &def.required_scopes {
                    if !granted.contains(req.as_str()) {
                        task.state = TaskState::Paused;
                        task.updated_at = now_secs();
                        return Err(format!("TASK_SCOPE_REVOKED: отсутствует scope '{req}'"));
                    }
                }
                let ts = now_secs();
                task.state = TaskState::Running;
                task.current_step += 1;
                task.updated_at = ts;
                let call = ToolCall {
                    tool_id: task.tool_id.clone(),
                    arguments: task.arguments.clone(),
                    call_id: format!("task-{}-s{}", task.id, task.current_step),
                    task_id: task.id.clone(),
                    session_id: "scheduler".into(),
                    requested_by: "task_scheduler".into(),
                    contract_version: DEFAULT_CONTRACT_VERSION.into(),
                };
                (call, ts, def.side_effects)
            };
            let flag = Arc::new(AtomicBool::new(false));
            st.cancel_flags.insert(task_id.to_string(), flag.clone());
            save_if_configured(&st);
            (call, flag, ts, tool_side_effects)
        };

        let result = execute_pipeline_with_registry(registry, call, None, Some(cancel_flag));
        let finished_at = now_secs();

        let mut st = self.state.lock().unwrap();
        st.cancel_flags.remove(task_id);
        let task = st.tasks.get_mut(task_id).ok_or("TASK_NOT_FOUND")?;
        // Cancellation can arrive while the executor is outside the lock. Do
        // not let the executor overwrite the terminal state recorded by cancel.
        if task.state == TaskState::Cancelled {
            let finished_at = now_secs();
            push_history(
                task,
                TaskRunRecord {
                    started_at,
                    finished_at,
                    status: TaskState::Cancelled,
                    message: "Задача отменена пользователем".into(),
                    side_effects: tool_side_effects,
                    audit_record_id: None,
                },
            );
            task.updated_at = finished_at;
            let out = task.clone();
            save_if_configured(&st);
            return Ok(out);
        }

        let (run_state, next_state, next_run_at) = match result.status {
            ToolResultStatus::Success => match task.schedule {
                TaskSchedule::Interval { interval_secs } => (
                    TaskState::Completed,
                    TaskState::Scheduled,
                    Some(finished_at + interval_secs.max(1)),
                ),
                _ => (TaskState::Completed, TaskState::Completed, None),
            },
            ToolResultStatus::ConfirmationRequired => (TaskState::NeedsApproval, TaskState::NeedsApproval, None),
            ToolResultStatus::Cancelled => (TaskState::Cancelled, TaskState::Cancelled, None),
            _ => (TaskState::Failed, TaskState::Failed, None),
        };

        task.state = next_state;
        task.next_run_at = next_run_at;
        task.checkpoint = Some(format!("step-{}:{:?}", task.current_step, run_state));
        task.updated_at = finished_at;
        push_history(
            task,
            TaskRunRecord {
                started_at,
                finished_at,
                status: run_state,
                message: result.message.unwrap_or_else(|| format!("{:?}", result.status)),
                side_effects: tool_side_effects,
                audit_record_id: result.audit_record_id,
            },
        );

        let out = task.clone();
        save_if_configured(&st);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_task_lifecycle_pause_resume_cancel_and_scope_revoke() {
        let reg = ToolRegistry::with_builtins();
        let mgr = TaskManager::new();
        let task = mgr
            .create(
                &reg,
                CreateTaskInput {
                    name: "Skills check".into(),
                    tool_id: "list_available_skills".into(),
                    arguments: json!({}),
                    schedule: TaskSchedule::Interval { interval_secs: 60 },
                    allowed_scopes: vec!["skills:read".into()],
                },
            )
            .unwrap();
        assert_eq!(task.state, TaskState::Scheduled);

        let paused = mgr.pause(&task.id).unwrap();
        assert_eq!(paused.state, TaskState::Paused);
        assert!(mgr.run_now(&reg, &task.id).is_err());

        let resumed = mgr.resume(&task.id).unwrap();
        assert_eq!(resumed.state, TaskState::Scheduled);

        // Revoking scopes blocks execution and pauses task
        let revoked = mgr.revoke_scopes(&task.id).unwrap();
        assert!(revoked.allowed_scopes.is_empty());
        assert_eq!(revoked.state, TaskState::Paused);

        let cancelled = mgr.cancel(&task.id).unwrap();
        assert_eq!(cancelled.state, TaskState::Cancelled);
    }

    #[test]
    fn test_scheduler_selects_only_due_runnable_tasks() {
        let reg = ToolRegistry::with_builtins();
        let mgr = TaskManager::new();
        let now = now_secs();
        let due = mgr.create(
            &reg,
            CreateTaskInput {
                name: "Due task".into(),
                tool_id: "list_available_skills".into(),
                arguments: json!({}),
                schedule: TaskSchedule::Once { run_at_unix_secs: now.saturating_sub(1) },
                allowed_scopes: vec!["skills:read".into()],
            },
        ).unwrap();
        let future = mgr.create(
            &reg,
            CreateTaskInput {
                name: "Future task".into(),
                tool_id: "list_available_skills".into(),
                arguments: json!({}),
                schedule: TaskSchedule::Once { run_at_unix_secs: now + 3600 },
                allowed_scopes: vec!["skills:read".into()],
            },
        ).unwrap();
        let paused = mgr.create(
            &reg,
            CreateTaskInput {
                name: "Paused task".into(),
                tool_id: "list_available_skills".into(),
                arguments: json!({}),
                schedule: TaskSchedule::Once { run_at_unix_secs: now.saturating_sub(1) },
                allowed_scopes: vec!["skills:read".into()],
            },
        ).unwrap();
        mgr.pause(&paused.id).unwrap();
        let ids = mgr.due_task_ids(now);
        assert!(ids.contains(&due.id));
        assert!(!ids.contains(&future.id));
        assert!(!ids.contains(&paused.id));
    }

    #[test]
    fn test_recovery_never_blindly_retries_side_effects() {
        let reg = ToolRegistry::with_builtins();
        let path = std::env::temp_dir().join(format!("jarvis_tasks_test_{}.json", Uuid::new_v4()));
        let mgr = TaskManager::with_file(path.clone());

        let side_effect_task = mgr
            .create(
                &reg,
                CreateTaskInput {
                    name: "Recycle temp".into(),
                    tool_id: "jarvis_recycle_file".into(),
                    arguments: json!({ "path": "C:\\tmp\\a.txt" }),
                    schedule: TaskSchedule::Immediate,
                    allowed_scopes: vec!["fs:delete".into()],
                },
            )
            .unwrap();

        let readonly_task = mgr
            .create(
                &reg,
                CreateTaskInput {
                    name: "Check skills".into(),
                    tool_id: "list_available_skills".into(),
                    arguments: json!({}),
                    schedule: TaskSchedule::Immediate,
                    allowed_scopes: vec!["skills:read".into()],
                },
            )
            .unwrap();

        // Simulate crash mid-flight
        {
            let mut st = mgr.state.lock().unwrap();
            st.tasks.get_mut(&side_effect_task.id).unwrap().state = TaskState::Running;
            st.tasks.get_mut(&readonly_task.id).unwrap().state = TaskState::Running;
            save_if_configured(&st);
        }

        let reloaded = TaskManager::with_file(path.clone());
        assert_eq!(reloaded.recover_after_restart(&reg).unwrap(), 2);

        let list = reloaded.list();
        let se = list.iter().find(|t| t.id == side_effect_task.id).unwrap();
        let ro = list.iter().find(|t| t.id == readonly_task.id).unwrap();
        assert_eq!(se.state, TaskState::NeedsApproval);
        assert_eq!(ro.state, TaskState::Queued);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_sensitive_task_requires_fresh_approval_and_args_change_resets_checkpoint() {
        let reg = ToolRegistry::with_builtins();
        let mgr = TaskManager::new();
        let task = mgr
            .create(
                &reg,
                CreateTaskInput {
                    name: "Toggle startup".into(),
                    tool_id: "jarvis_toggle_startup".into(),
                    arguments: json!({ "item_id": "HKCU\\Run:Demo", "enable": false }),
                    schedule: TaskSchedule::Immediate,
                    allowed_scopes: vec!["startup:write".into()],
                },
            )
            .unwrap();

        let ran = mgr.run_now(&reg, &task.id).unwrap();
        assert_eq!(ran.state, TaskState::NeedsApproval);
        assert!(ran.checkpoint.is_some());

        // Changing args invalidates checkpoint and stays NeedsApproval
        let changed = mgr
            .update_args(&task.id, json!({ "item_id": "HKCU\\Run:Other", "enable": true }))
            .unwrap();
        assert!(changed.checkpoint.is_none());
        assert_eq!(changed.state, TaskState::NeedsApproval);
    }
}
