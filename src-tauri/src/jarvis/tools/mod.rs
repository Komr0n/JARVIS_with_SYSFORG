pub mod contracts;
pub mod registry;
pub mod validator;

pub use contracts::*;
pub use registry::*;
pub use validator::*;

use once_cell::sync::Lazy;

pub static TOOL_REGISTRY: Lazy<ToolRegistry> = Lazy::new(ToolRegistry::with_builtins);

#[tauri::command]
pub fn tools_list() -> Vec<ToolDefinition> {
    TOOL_REGISTRY.list()
}

#[tauri::command]
pub fn tools_get(tool_id: String) -> Option<ToolDefinition> {
    TOOL_REGISTRY.get(&tool_id)
}

#[tauri::command]
pub fn tools_validate(call: ToolCall) -> ValidationReport {
    match validate_call(&TOOL_REGISTRY, &call) {
        Ok(def) => ValidationReport {
            valid: true,
            tool_id: def.tool_id,
            error: None,
            metadata: Default::default(),
        },
        Err(e) => ValidationReport {
            valid: false,
            tool_id: call.tool_id,
            error: Some(e),
            metadata: Default::default(),
        },
    }
}
