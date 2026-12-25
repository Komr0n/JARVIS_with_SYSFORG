pub mod manager;
pub use manager::*;

use crate::jarvis::tools::TOOL_REGISTRY;
use once_cell::sync::Lazy;

pub static INTEGRATION_MANAGER: Lazy<IntegrationManager> = Lazy::new(|| {
    if let Some(dir) = dirs::data_dir() {
        IntegrationManager::with_file(dir.join("sysforge").join("jarvis-integrations-v1.json"))
    } else {
        IntegrationManager::new()
    }
});

#[tauri::command]
pub fn integrations_list() -> Vec<IntegrationView> {
    INTEGRATION_MANAGER.list()
}

#[tauri::command]
pub fn integrations_register(input: RegisterIntegrationInput) -> Result<IntegrationView, String> {
    INTEGRATION_MANAGER.register(input)
}

#[tauri::command]
pub fn integrations_set_enabled(id: String, enabled: bool) -> Result<IntegrationView, String> {
    INTEGRATION_MANAGER.set_enabled(&TOOL_REGISTRY, &id, enabled)
}

#[tauri::command]
pub fn integrations_set_secret(id: String, secret: String) -> Result<(), String> {
    INTEGRATION_MANAGER.set_secret(&id, &secret)
}

#[tauri::command]
pub fn integrations_revoke(id: String) -> Result<IntegrationView, String> {
    INTEGRATION_MANAGER.revoke(&TOOL_REGISTRY, &id)
}

#[tauri::command]
pub fn integrations_discover_mcp_tools(
    server_id: String,
    tools: Vec<McpToolDiscoveryInput>,
) -> Result<IntegrationView, String> {
    INTEGRATION_MANAGER.discover_mcp_tools(&TOOL_REGISTRY, &server_id, tools)
}

#[tauri::command]
pub fn integrations_approve_mcp_tool(
    server_id: String,
    namespaced_id: String,
    approved: bool,
) -> Result<IntegrationView, String> {
    INTEGRATION_MANAGER.approve_mcp_tool(&TOOL_REGISTRY, &server_id, &namespaced_id, approved)
}
