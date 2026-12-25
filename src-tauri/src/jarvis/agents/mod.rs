pub mod coordinator;
pub mod roles;

pub use coordinator::*;
pub use roles::*;

#[tauri::command]
pub fn agents_list_roles() -> Vec<RoleProfile> {
    builtin_role_profiles()
}

#[tauri::command]
pub fn agents_delegate_task(request: SubagentTaskRequest) -> SubagentReport {
    run_subagent_task(request)
}

#[tauri::command]
pub fn agents_cancel_task(task_id: String) -> bool {
    cancel_subagent_task(&task_id)
}

#[tauri::command]
pub fn agents_check_conflicts(reports: Vec<SubagentReport>) -> Vec<String> {
    detect_conflicts(&reports)
}
