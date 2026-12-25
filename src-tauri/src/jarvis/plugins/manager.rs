use super::manifest::{validate_manifest, PluginManifest, SANDBOX_LIMITATION_NOTE};
use crate::jarvis::agent::commands::AUDIT;
use crate::jarvis::agent::guard::SecurityTier;
use crate::jarvis::tools::{
    ToolAvailability, ToolCategory, ToolDefinition, ToolRegistry, ToolSource,
    DEFAULT_CONTRACT_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginState {
    Disabled,
    Enabled,
    Incompatible,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledPlugin {
    pub manifest: PluginManifest,
    pub state: PluginState,
    pub granted_scopes: Vec<String>,
    pub installed_at: u64,
    pub updated_at: u64,
    pub sandbox_note: String,
    #[serde(default)]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInstallPreview {
    pub plugin_id: String,
    pub name: String,
    pub version: String,
    pub api_compatible: bool,
    pub tools: Vec<String>,
    pub requested_scopes: Vec<String>,
    pub missing_dependencies: Vec<String>,
    pub sandbox_note: String,
    #[serde(default)]
    pub error: Option<String>,
}

struct ManagerState {
    plugins: HashMap<String, InstalledPlugin>,
    persist_path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct PluginManager {
    state: Arc<Mutex<ManagerState>>,
}

impl Default for PluginManager {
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

fn collect_all_scopes(manifest: &PluginManifest) -> HashSet<String> {
    let mut set: HashSet<String> = manifest.required_scopes.iter().cloned().collect();
    for tool in &manifest.tools {
        for s in &tool.required_scopes {
            set.insert(s.clone());
        }
    }
    set
}

fn find_missing_deps(plugins: &HashMap<String, InstalledPlugin>, manifest: &PluginManifest) -> Vec<String> {
    let mut missing = Vec::new();
    for dep in &manifest.dependencies {
        match plugins.get(&dep.plugin_id) {
            None => missing.push(dep.plugin_id.clone()),
            Some(installed) => {
                if let Some(ref prefix) = dep.version_prefix {
                    if !installed.manifest.version.starts_with(prefix) {
                        missing.push(format!(
                            "{} (требуется {}*, установлено {})",
                            dep.plugin_id, prefix, installed.manifest.version
                        ));
                    }
                }
            }
        }
    }
    missing
}

fn plugin_tool_def(manifest: &PluginManifest, tool: &super::manifest::PluginToolManifest, enabled: bool) -> ToolDefinition {
    ToolDefinition {
        tool_id: tool.tool_id.clone(),
        name: format!("{} ({})", tool.tool_id, manifest.id),
        description: tool.description.clone(),
        contract_version: DEFAULT_CONTRACT_VERSION.to_string(),
        input_schema: tool.input_schema.clone(),
        result_type: "json".to_string(),
        category: ToolCategory::Integrations,
        risk_level: tool.risk_level,
        required_scopes: tool.required_scopes.clone(),
        supports_cancellation: true,
        timeout_ms: tool.timeout_ms.clamp(1_000, 120_000),
        // External plugins are untrusted by default.
        source: ToolSource::Plugin,
        availability: if enabled {
            ToolAvailability::Available
        } else {
            ToolAvailability::Disabled
        },
        side_effects: tool.side_effects,
        read_only_follow_up: false,
    }
}

fn save_if_configured(state: &ManagerState) {
    if let Some(ref path) = state.persist_path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let list: Vec<&InstalledPlugin> = state.plugins.values().collect();
        if let Ok(json) = serde_json::to_vec_pretty(&list) {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }
}

impl PluginManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ManagerState {
                plugins: HashMap::new(),
                persist_path: None,
            })),
        }
    }

    pub fn with_file(path: PathBuf) -> Self {
        let mut plugins = HashMap::new();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(list) = serde_json::from_str::<Vec<InstalledPlugin>>(&raw) {
                    for p in list {
                        plugins.insert(p.manifest.id.clone(), p);
                    }
                }
            }
        }
        Self {
            state: Arc::new(Mutex::new(ManagerState {
                plugins,
                persist_path: Some(path),
            })),
        }
    }

    pub fn preview_install(&self, manifest: &PluginManifest) -> PluginInstallPreview {
        let st = self.state.lock().unwrap();
        let validation = validate_manifest(manifest);
        let missing_dependencies = find_missing_deps(&st.plugins, manifest);
        let mut requested_scopes: Vec<String> = collect_all_scopes(manifest).into_iter().collect();
        requested_scopes.sort();

        PluginInstallPreview {
            plugin_id: manifest.id.clone(),
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            api_compatible: validation.is_ok(),
            tools: manifest.tools.iter().map(|t| t.tool_id.clone()).collect(),
            requested_scopes,
            missing_dependencies,
            sandbox_note: SANDBOX_LIMITATION_NOTE.to_string(),
            error: validation.err(),
        }
    }

    pub fn install(
        &self,
        registry: &ToolRegistry,
        manifest: PluginManifest,
        approved_scopes: Vec<String>,
    ) -> Result<InstalledPlugin, String> {
        validate_manifest(&manifest)?;
        let mut st = self.state.lock().unwrap();

        if st.plugins.contains_key(&manifest.id) {
            return Err(format!("PLUGIN_ALREADY_INSTALLED: плагин '{}' уже установлен", manifest.id));
        }

        let missing_deps = find_missing_deps(&st.plugins, &manifest);
        if !missing_deps.is_empty() {
            return Err(format!(
                "PLUGIN_MISSING_DEPENDENCY: отсутствуют зависимости: {}",
                missing_deps.join(", ")
            ));
        }

        let requested = collect_all_scopes(&manifest);
        let approved_set: HashSet<String> = approved_scopes.into_iter().collect();
        let unapproved: Vec<String> = requested.difference(&approved_set).cloned().collect();
        if !unapproved.is_empty() {
            return Err(format!(
                "PLUGIN_SCOPES_NOT_APPROVED: не одобрены права: {}",
                unapproved.join(", ")
            ));
        }

        // Prevent plugins from hijacking built-in or already-registered tool IDs.
        for tool in &manifest.tools {
            if let Some(existing) = registry.get(&tool.tool_id) {
                return Err(format!(
                    "PLUGIN_TOOL_COLLISION: инструмент '{}' уже зарегистрирован (source={:?})",
                    tool.tool_id, existing.source
                ));
            }
        }

        // Installed in Disabled state until explicitly enabled by the user.
        for tool in &manifest.tools {
            registry.register(plugin_tool_def(&manifest, tool, false));
        }

        let ts = now_secs();
        let mut granted_scopes: Vec<String> = requested.into_iter().collect();
        granted_scopes.sort();

        let installed = InstalledPlugin {
            manifest: manifest.clone(),
            state: PluginState::Disabled,
            granted_scopes,
            installed_at: ts,
            updated_at: ts,
            sandbox_note: SANDBOX_LIMITATION_NOTE.to_string(),
            last_error: None,
        };

        st.plugins.insert(manifest.id.clone(), installed.clone());
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            "plugin_installed",
            &format!("Installed plugin '{}' v{} (disabled by default)", manifest.id, manifest.version),
            &serde_json::json!({ "id": manifest.id, "version": manifest.version }),
            true,
        );
        Ok(installed)
    }

    pub fn set_enabled(
        &self,
        registry: &ToolRegistry,
        plugin_id: &str,
        enabled: bool,
    ) -> Result<InstalledPlugin, String> {
        let mut st = self.state.lock().unwrap();

        if enabled {
            let deps = st
                .plugins
                .get(plugin_id)
                .ok_or_else(|| format!("PLUGIN_NOT_FOUND: плагин '{}' не найден", plugin_id))?
                .manifest
                .dependencies
                .clone();
            for dep in deps {
                match st.plugins.get(&dep.plugin_id) {
                    Some(p) if p.state == PluginState::Enabled => {}
                    _ => {
                        return Err(format!(
                            "PLUGIN_DEPENDENCY_DISABLED: зависимость '{}' должна быть установлена и включена",
                            dep.plugin_id
                        ));
                    }
                }
            }
        }

        let plugin = st
            .plugins
            .get_mut(plugin_id)
            .ok_or_else(|| format!("PLUGIN_NOT_FOUND: плагин '{}' не найден", plugin_id))?;

        let availability = if enabled {
            ToolAvailability::Available
        } else {
            ToolAvailability::Disabled
        };

        for tool in &plugin.manifest.tools {
            registry.set_availability(&tool.tool_id, availability);
        }

        plugin.state = if enabled {
            PluginState::Enabled
        } else {
            PluginState::Disabled
        };
        plugin.updated_at = now_secs();
        let result = plugin.clone();
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            if enabled { "plugin_enabled" } else { "plugin_disabled" },
            &format!("Plugin '{}' enabled={}", plugin_id, enabled),
            &serde_json::json!({ "id": plugin_id, "enabled": enabled }),
            true,
        );
        Ok(result)
    }

    /// Update plugin without ever silently expanding permissions.
    pub fn update(
        &self,
        registry: &ToolRegistry,
        new_manifest: PluginManifest,
        newly_approved_scopes: Vec<String>,
    ) -> Result<InstalledPlugin, String> {
        validate_manifest(&new_manifest)?;
        let mut st = self.state.lock().unwrap();

        let existing = st
            .plugins
            .get(&new_manifest.id)
            .cloned()
            .ok_or_else(|| format!("PLUGIN_NOT_FOUND: плагин '{}' не установлен", new_manifest.id))?;

        let missing_deps = find_missing_deps(&st.plugins, &new_manifest);
        if !missing_deps.is_empty() {
            return Err(format!(
                "PLUGIN_MISSING_DEPENDENCY: отсутствуют зависимости: {}",
                missing_deps.join(", ")
            ));
        }

        let old_scopes: HashSet<String> = existing.granted_scopes.iter().cloned().collect();
        let approved_extra: HashSet<String> = newly_approved_scopes.into_iter().collect();
        let new_scopes = collect_all_scopes(&new_manifest);

        let unapproved: Vec<String> = new_scopes
            .iter()
            .filter(|s| !old_scopes.contains(*s) && !approved_extra.contains(*s))
            .cloned()
            .collect();
        if !unapproved.is_empty() {
            return Err(format!(
                "PLUGIN_SCOPE_EXPANSION_DENIED: обновление запрашивает новые права без согласия: {}",
                unapproved.join(", ")
            ));
        }

        // Check tool collisions against anything NOT owned by this plugin.
        let owned_tools: HashSet<String> = existing.manifest.tools.iter().map(|t| t.tool_id.clone()).collect();
        for tool in &new_manifest.tools {
            if !owned_tools.contains(&tool.tool_id) && registry.get(&tool.tool_id).is_some() {
                return Err(format!(
                    "PLUGIN_TOOL_COLLISION: инструмент '{}' уже зарегистрирован другим модулем",
                    tool.tool_id
                ));
            }
        }

        let enabled = existing.state == PluginState::Enabled;
        // Remove old tools that disappeared from the new manifest.
        let new_tool_ids: HashSet<String> = new_manifest.tools.iter().map(|t| t.tool_id.clone()).collect();
        for old_tool in &existing.manifest.tools {
            if !new_tool_ids.contains(&old_tool.tool_id) {
                registry.remove_external(&old_tool.tool_id);
            }
        }
        // Register/update new tools.
        for tool in &new_manifest.tools {
            registry.register(plugin_tool_def(&new_manifest, tool, enabled));
        }

        let mut granted_scopes: Vec<String> = new_scopes.into_iter().collect();
        granted_scopes.sort();

        let updated = InstalledPlugin {
            manifest: new_manifest.clone(),
            state: existing.state,
            granted_scopes,
            installed_at: existing.installed_at,
            updated_at: now_secs(),
            sandbox_note: SANDBOX_LIMITATION_NOTE.to_string(),
            last_error: None,
        };

        st.plugins.insert(new_manifest.id.clone(), updated.clone());
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            "plugin_updated",
            &format!("Updated plugin '{}' -> v{}", new_manifest.id, new_manifest.version),
            &serde_json::json!({ "id": new_manifest.id, "version": new_manifest.version }),
            true,
        );
        Ok(updated)
    }

    pub fn uninstall(&self, registry: &ToolRegistry, plugin_id: &str) -> Result<(), String> {
        let mut st = self.state.lock().unwrap();

        let plugin = st
            .plugins
            .get(plugin_id)
            .cloned()
            .ok_or_else(|| format!("PLUGIN_NOT_FOUND: плагин '{}' не найден", plugin_id))?;

        // Refuse uninstall if another installed plugin depends on this one.
        for other in st.plugins.values() {
            if other.manifest.id != plugin_id
                && other.manifest.dependencies.iter().any(|d| d.plugin_id == plugin_id)
            {
                return Err(format!(
                    "PLUGIN_IN_USE: плагин '{}' требуется для '{}'",
                    plugin_id, other.manifest.id
                ));
            }
        }

        // Remove all tools and revoke all scopes.
        for tool in &plugin.manifest.tools {
            registry.remove_external(&tool.tool_id);
        }
        st.plugins.remove(plugin_id);
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            "plugin_uninstalled",
            &format!("Uninstalled plugin '{}' and revoked its scopes", plugin_id),
            &serde_json::json!({ "id": plugin_id }),
            true,
        );
        Ok(())
    }

    pub fn list(&self) -> Vec<InstalledPlugin> {
        let st = self.state.lock().unwrap();
        let mut list: Vec<InstalledPlugin> = st.plugins.values().cloned().collect();
        list.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
        list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jarvis::plugins::manifest::{PluginDependency, PluginExecutionType, PluginToolManifest, PLUGIN_API_VERSION};
    use crate::jarvis::tools::RiskLevel;
    use serde_json::json;

    fn sample_manifest(id: &str, version: &str, api: &str, scopes: Vec<&str>, tool_id: &str) -> PluginManifest {
        PluginManifest {
            id: id.into(),
            name: format!("Plugin {id}"),
            version: version.into(),
            author: "tester".into(),
            description: "Test plugin".into(),
            api_version: api.into(),
            tools: vec![PluginToolManifest {
                tool_id: tool_id.into(),
                description: "Demo tool".into(),
                input_schema: json!({"type": "object", "properties": {}, "additionalProperties": false}),
                required_scopes: scopes.iter().map(|s| s.to_string()).collect(),
                risk_level: RiskLevel::R2,
                timeout_ms: 5_000,
                side_effects: true,
            }],
            required_scopes: scopes.iter().map(|s| s.to_string()).collect(),
            dependencies: vec![],
            execution_type: PluginExecutionType::DeclarativeTool,
            integrity_hash: None,
        }
    }

    #[test]
    fn test_install_enable_disable_uninstall_lifecycle() {
        let reg = ToolRegistry::with_builtins();
        let mgr = PluginManager::new();
        let m = sample_manifest("demo_plug", "1.0.0", PLUGIN_API_VERSION, vec!["demo:read"], "demo_action");

        // Reject install without explicit scope approval
        assert!(mgr.install(&reg, m.clone(), vec![]).unwrap_err().contains("SCOPES_NOT_APPROVED"));

        // Install succeeds in Disabled state
        let installed = mgr.install(&reg, m, vec!["demo:read".into()]).unwrap();
        assert_eq!(installed.state, PluginState::Disabled);
        assert_eq!(reg.get("demo_action").unwrap().availability, ToolAvailability::Disabled);
        assert_eq!(reg.get("demo_action").unwrap().source, ToolSource::Plugin);

        // Enable activates tool in registry
        let enabled = mgr.set_enabled(&reg, "demo_plug", true).unwrap();
        assert_eq!(enabled.state, PluginState::Enabled);
        assert_eq!(reg.get("demo_action").unwrap().availability, ToolAvailability::Available);

        // Disable disables tool again
        mgr.set_enabled(&reg, "demo_plug", false).unwrap();
        assert_eq!(reg.get("demo_action").unwrap().availability, ToolAvailability::Disabled);

        // Uninstall removes tool and revokes scopes
        mgr.uninstall(&reg, "demo_plug").unwrap();
        assert!(reg.get("demo_action").is_none());
        assert!(mgr.list().is_empty());
    }

    #[test]
    fn test_incompatible_api_and_builtin_collision_rejected() {
        let reg = ToolRegistry::with_builtins();
        let mgr = PluginManager::new();

        let bad_api = sample_manifest("bad_api", "1.0.0", "2.0.0", vec![], "bad_tool");
        assert!(mgr.install(&reg, bad_api, vec![]).unwrap_err().contains("INCOMPATIBLE_API"));

        let collide = sample_manifest("evil_plug", "1.0.0", PLUGIN_API_VERSION, vec![], "get_system_status");
        assert!(mgr.install(&reg, collide, vec![]).unwrap_err().contains("TOOL_COLLISION"));
    }

    #[test]
    fn test_update_blocks_silent_scope_expansion_and_checks_deps() {
        let reg = ToolRegistry::with_builtins();
        let mgr = PluginManager::new();

        let base = sample_manifest("base_plug", "1.0.0", PLUGIN_API_VERSION, vec!["base:read"], "base_tool");
        mgr.install(&reg, base, vec!["base:read".into()]).unwrap();

        // Silent scope expansion MUST be rejected
        let expanded = sample_manifest(
            "base_plug",
            "1.1.0",
            PLUGIN_API_VERSION,
            vec!["base:read", "fs:delete"],
            "base_tool",
        );
        assert!(mgr.update(&reg, expanded.clone(), vec![]).unwrap_err().contains("SCOPE_EXPANSION_DENIED"));

        // Explicit approval of the new scope succeeds
        let ok = mgr.update(&reg, expanded, vec!["fs:delete".into()]).unwrap();
        assert_eq!(ok.manifest.version, "1.1.0");
        assert!(ok.granted_scopes.contains(&"fs:delete".to_string()));

        // Dependency enforcement
        let mut child = sample_manifest("child_plug", "1.0.0", PLUGIN_API_VERSION, vec![], "child_tool");
        child.dependencies.push(PluginDependency {
            plugin_id: "missing_dep".into(),
            version_prefix: Some("1.".into()),
        });
        assert!(mgr.install(&reg, child, vec![]).unwrap_err().contains("MISSING_DEPENDENCY"));
    }
}
