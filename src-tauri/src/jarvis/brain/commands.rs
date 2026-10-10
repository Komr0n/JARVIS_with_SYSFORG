use super::keyring_store::KeyringStore;
use super::memory::{MemoryBudgetStatus, MemoryCoordinator};
use super::router::{BrainChatRequest, BrainChatResponse, BrainConfig, BrainRouter};
use once_cell::sync::Lazy;

static MEMORY: Lazy<MemoryCoordinator> = Lazy::new(|| MemoryCoordinator::default());
static ROUTER: Lazy<BrainRouter> = Lazy::new(|| BrainRouter::new(MEMORY.clone()));

#[tauri::command]
pub async fn brain_chat(req: BrainChatRequest) -> Result<BrainChatResponse, String> {
    ROUTER.chat(req).await
}

#[tauri::command]
pub fn brain_get_config() -> Result<BrainConfig, String> {
    Ok(ROUTER.get_config())
}

#[tauri::command]
pub fn brain_update_config(config: BrainConfig) -> Result<(), String> {
    ROUTER.update_config(config);
    Ok(())
}

#[tauri::command]
pub fn brain_set_api_key(provider: String, api_key: String) -> Result<(), String> {
    KeyringStore::set_api_key(&provider, &api_key)
}

#[tauri::command]
pub fn brain_delete_api_key(provider: String) -> Result<(), String> {
    KeyringStore::delete_api_key(&provider)
}

#[tauri::command]
pub fn brain_has_api_key(provider: String) -> Result<bool, String> {
    Ok(KeyringStore::has_api_key(&provider))
}

#[tauri::command]
pub fn brain_get_configured_providers() -> Result<Vec<String>, String> {
    Ok(KeyringStore::list_configured_providers())
}

#[tauri::command]
pub fn brain_get_memory_status() -> Result<MemoryBudgetStatus, String> {
    Ok(MEMORY.get_status())
}

#[tauri::command]
pub async fn brain_check_online() -> Result<bool, String> {
    Ok(BrainRouter::is_online().await)
}
