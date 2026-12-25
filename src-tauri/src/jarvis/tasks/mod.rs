pub mod manager;
pub use manager::*;

use crate::jarvis::tools::TOOL_REGISTRY;
use once_cell::sync::Lazy;

pub static TASK_MANAGER: Lazy<TaskManager> = Lazy::new(|| {
    if let Some(dir) = dirs::data_dir() {
        TaskManager::with_file(dir.join("sysforge").join("jarvis-tasks-v1.json"))
    } else {
        TaskManager::new()
    }
});

#[tauri::command]
pub fn tasks_list() -> Vec<BackgroundTask> {
    TASK_MANAGER.list()
}

#[tauri::command]
pub fn tasks_create(input: CreateTaskInput) -> Result<BackgroundTask, String> {
    TASK_MANAGER.create(&TOOL_REGISTRY, input)
}

#[tauri::command]
pub fn tasks_pause(task_id: String) -> Result<BackgroundTask, String> {
    TASK_MANAGER.pause(&task_id)
}

#[tauri::command]
pub fn tasks_resume(task_id: String) -> Result<BackgroundTask, String> {
    TASK_MANAGER.resume(&task_id)
}

#[tauri::command]
pub fn tasks_cancel(task_id: String) -> Result<BackgroundTask, String> {
    TASK_MANAGER.cancel(&task_id)
}

#[tauri::command]
pub fn tasks_run_now(task_id: String) -> Result<BackgroundTask, String> {
    TASK_MANAGER.run_now(&TOOL_REGISTRY, &task_id)
}

#[tauri::command]
pub fn tasks_revoke_scopes(task_id: String) -> Result<BackgroundTask, String> {
    TASK_MANAGER.revoke_scopes(&task_id)
}

#[tauri::command]
pub fn tasks_recover() -> Result<usize, String> {
    TASK_MANAGER.recover_after_restart(&TOOL_REGISTRY)
}
