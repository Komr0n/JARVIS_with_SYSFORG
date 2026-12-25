pub mod manager;
pub mod manifest;

pub use manager::*;
pub use manifest::*;

use crate::jarvis::tools::TOOL_REGISTRY;
use once_cell::sync::Lazy;

pub static PLUGIN_MANAGER: Lazy<PluginManager> = Lazy::new(|| {
    if let Some(dir) = dirs::data_dir() {
        PluginManager::with_file(dir.join("sysforge").join("jarvis-plugins-v1.json"))
    } else {
        PluginManager::new()
    }
});

#[tauri::command]
pub fn plugins_list() -> Vec<InstalledPlugin> {
    PLUGIN_MANAGER.list()
}

#[tauri::command]
pub fn plugins_preview_install(manifest: PluginManifest) -> PluginInstallPreview {
    PLUGIN_MANAGER.preview_install(&manifest)
}

#[tauri::command]
pub fn plugins_install(
    manifest: PluginManifest,
    approved_scopes: Vec<String>,
) -> Result<InstalledPlugin, String> {
    PLUGIN_MANAGER.install(&TOOL_REGISTRY, manifest, approved_scopes)
}

#[tauri::command]
pub fn plugins_set_enabled(plugin_id: String, enabled: bool) -> Result<InstalledPlugin, String> {
    PLUGIN_MANAGER.set_enabled(&TOOL_REGISTRY, &plugin_id, enabled)
}

#[tauri::command]
pub fn plugins_update(
    manifest: PluginManifest,
    newly_approved_scopes: Vec<String>,
) -> Result<InstalledPlugin, String> {
    PLUGIN_MANAGER.update(&TOOL_REGISTRY, manifest, newly_approved_scopes)
}

#[tauri::command]
pub fn plugins_uninstall(plugin_id: String) -> Result<(), String> {
    PLUGIN_MANAGER.uninstall(&TOOL_REGISTRY, &plugin_id)
}
