use crate::jarvis::agent::commands::AUDIT;
use crate::jarvis::agent::guard::SecurityTier;
use crate::jarvis::brain::keyring_store::KeyringStore;
use crate::jarvis::brain::redaction::Redactor;
use crate::jarvis::tools::{
    RiskLevel, ToolAvailability, ToolCategory, ToolDefinition, ToolRegistry, ToolSource,
    DEFAULT_CONTRACT_VERSION,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationKind {
    Telegram,
    Calendar,
    Reminders,
    WebSearch,
    McpServer,
    RestApi,
    Monitoring,
    Notifications,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationStatus {
    Disconnected,
    Connected,
    Disabled,
    Error,
    AuthExpired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredMcpTool {
    pub namespaced_id: String,
    pub original_name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    pub required_scopes: Vec<String>,
    pub approved: bool,
}

/// Persisted integration metadata. Secrets are NEVER stored in this struct or JSON file;
/// they live exclusively in OS Keyring under `integration:<id>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationRecord {
    pub id: String,
    pub name: String,
    pub kind: IntegrationKind,
    pub enabled: bool,
    pub status: IntegrationStatus,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub rate_limit_per_min: u32,
    #[serde(default)]
    pub discovered_tools: Vec<DiscoveredMcpTool>,
    #[serde(default)]
    pub last_error: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct IntegrationView {
    #[serde(flatten)]
    pub record: IntegrationRecord,
    /// Reports whether a credential exists in OS keyring without ever exposing the secret value.
    pub secret_configured: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RegisterIntegrationInput {
    pub id: String,
    pub name: String,
    pub kind: IntegrationKind,
    #[serde(default)]
    pub endpoint: Option<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub rate_limit_per_min: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct McpToolDiscoveryInput {
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    #[serde(default)]
    pub required_scopes: Vec<String>,
}

struct ManagerState {
    integrations: HashMap<String, IntegrationRecord>,
    persist_path: Option<PathBuf>,
}

#[derive(Clone)]
pub struct IntegrationManager {
    state: Arc<Mutex<ManagerState>>,
}

impl Default for IntegrationManager {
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

fn is_valid_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && t.len() <= 64
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn keyring_key(integration_id: &str) -> String {
    format!("integration:{integration_id}")
}

fn save_if_configured(st: &ManagerState) {
    if let Some(ref path) = st.persist_path {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let list: Vec<&IntegrationRecord> = st.integrations.values().collect();
        if let Ok(json) = serde_json::to_vec_pretty(&list) {
            let tmp = path.with_extension("tmp");
            if fs::write(&tmp, json).is_ok() {
                let _ = fs::rename(&tmp, path);
            }
        }
    }
}

fn to_view(record: IntegrationRecord) -> IntegrationView {
    let secret_configured = KeyringStore::has_api_key(&keyring_key(&record.id));
    IntegrationView {
        record,
        secret_configured,
    }
}

fn make_mcp_tool_def(tool: &DiscoveredMcpTool, server_id: &str, available: bool) -> ToolDefinition {
    ToolDefinition {
        tool_id: tool.namespaced_id.clone(),
        name: format!("{} (MCP:{})", tool.original_name, server_id),
        description: tool.description.clone(),
        contract_version: DEFAULT_CONTRACT_VERSION.to_string(),
        input_schema: tool.input_schema.clone(),
        result_type: "json".to_string(),
        category: ToolCategory::Integrations,
        // External MCP tools are untrusted by default -> R2 minimum, always gated by PermissionPolicy.
        risk_level: RiskLevel::R2,
        required_scopes: tool.required_scopes.clone(),
        supports_cancellation: true,
        timeout_ms: 20_000,
        source: ToolSource::Mcp,
        availability: if available {
            ToolAvailability::Available
        } else {
            ToolAvailability::Disabled
        },
        side_effects: true,
        read_only_follow_up: false,
    }
}

impl IntegrationManager {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(ManagerState {
                integrations: HashMap::new(),
                persist_path: None,
            })),
        }
    }

    pub fn with_file(path: PathBuf) -> Self {
        let mut integrations = HashMap::new();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(list) = serde_json::from_str::<Vec<IntegrationRecord>>(&raw) {
                    for item in list {
                        integrations.insert(item.id.clone(), item);
                    }
                }
            }
        }
        Self {
            state: Arc::new(Mutex::new(ManagerState {
                integrations,
                persist_path: Some(path),
            })),
        }
    }

    /// Integrations are registered disabled & disconnected by default (opt-in only).
    pub fn register(&self, input: RegisterIntegrationInput) -> Result<IntegrationView, String> {
        if !is_valid_id(&input.id) {
            return Err("INTEGRATION_INVALID_ID: недопустимый идентификатор интеграции".into());
        }
        if input.name.trim().is_empty() || input.name.chars().count() > 120 {
            return Err("INTEGRATION_INVALID_NAME: некорректное имя интеграции".into());
        }
        if let Some(ref ep) = input.endpoint {
            if !ep.trim().is_empty()
                && !ep.starts_with("https://")
                && !ep.starts_with("http://localhost")
                && !ep.starts_with("http://127.0.0.1")
                && !ep.starts_with("stdio://")
            {
                return Err("INTEGRATION_INVALID_ENDPOINT: разрешены https://, localhost или stdio://".into());
            }
        }

        let mut st = self.state.lock().unwrap();
        if st.integrations.contains_key(&input.id) {
            return Err(format!("INTEGRATION_EXISTS: '{}' уже зарегистрирована", input.id));
        }

        let ts = now_secs();
        let record = IntegrationRecord {
            id: input.id.clone(),
            name: input.name.trim().to_string(),
            kind: input.kind,
            enabled: false,
            status: IntegrationStatus::Disconnected,
            endpoint: input.endpoint,
            scopes: input.scopes,
            rate_limit_per_min: input.rate_limit_per_min.unwrap_or(60).clamp(1, 600),
            discovered_tools: vec![],
            last_error: None,
            created_at: ts,
            updated_at: ts,
        };
        st.integrations.insert(record.id.clone(), record.clone());
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T1,
            "integration_registered",
            &format!("Registered integration '{}' ({:?}, disabled by default)", record.id, record.kind),
            &serde_json::json!({ "id": record.id, "kind": record.kind }),
            false,
        );
        Ok(to_view(record))
    }

    pub fn list(&self) -> Vec<IntegrationView> {
        let st = self.state.lock().unwrap();
        let mut items: Vec<IntegrationView> = st
            .integrations
            .values()
            .cloned()
            .map(to_view)
            .collect();
        items.sort_by(|a, b| a.record.id.cmp(&b.record.id));
        items
    }

    pub fn set_enabled(
        &self,
        registry: &ToolRegistry,
        id: &str,
        enabled: bool,
    ) -> Result<IntegrationView, String> {
        let mut st = self.state.lock().unwrap();
        let out = {
            let rec = st.integrations.get_mut(id).ok_or("INTEGRATION_NOT_FOUND")?;
            rec.enabled = enabled;
            rec.status = if enabled {
                // Enabling grants the local manager permission to use this
                // integration. It does not establish a remote connection.
                IntegrationStatus::Disconnected
            } else {
                IntegrationStatus::Disabled
            };
            rec.updated_at = now_secs();
            for tool in &rec.discovered_tools {
                registry.set_availability(
                    &tool.namespaced_id,
                    if enabled && tool.approved {
                        ToolAvailability::Available
                    } else {
                        ToolAvailability::Disabled
                    },
                );
            }
            rec.clone()
        };
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            if enabled { "integration_enabled" } else { "integration_disabled" },
            &format!("Integration '{id}' enabled={enabled}"),
            &serde_json::json!({ "id": id, "enabled": enabled }),
            true,
        );
        Ok(to_view(out))
    }

    /// Store or rotate secret inside OS Keyring only — never in JSON or audit logs.
    pub fn set_secret(&self, id: &str, secret: &str) -> Result<(), String> {
        {
            let st = self.state.lock().unwrap();
            if !st.integrations.contains_key(id) {
                return Err("INTEGRATION_NOT_FOUND".into());
            }
        }
        KeyringStore::set_api_key(&keyring_key(id), secret)?;
        AUDIT.record(
            SecurityTier::T2,
            "integration_secret_updated",
            &format!("Updated credential in OS keyring for integration '{id}'"),
            &serde_json::json!({ "id": id }),
            true,
        );
        Ok(())
    }

    /// Revoke access: delete OS keyring secret, disable integration, clear scopes,
    /// and unregister all MCP tools belonging to this integration.
    pub fn revoke(&self, registry: &ToolRegistry, id: &str) -> Result<IntegrationView, String> {
        let _ = KeyringStore::delete_api_key(&keyring_key(id));
        let mut st = self.state.lock().unwrap();
        let out = {
            let rec = st.integrations.get_mut(id).ok_or("INTEGRATION_NOT_FOUND")?;
            for tool in &rec.discovered_tools {
                registry.remove_external(&tool.namespaced_id);
            }
            rec.discovered_tools.clear();
            rec.scopes.clear();
            rec.enabled = false;
            rec.status = IntegrationStatus::Disconnected;
            rec.last_error = None;
            rec.updated_at = now_secs();
            rec.clone()
        };
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            "integration_revoked",
            &format!("Revoked integration '{id}' credentials, scopes, and MCP tools"),
            &serde_json::json!({ "id": id }),
            true,
        );
        Ok(to_view(out))
    }

    /// Discover MCP tools WITHOUT trusting or enabling them automatically.
    /// Tools are namespaced as `mcp.<server_id>.<tool_name>` and registered as `Disabled`.
    pub fn discover_mcp_tools(
        &self,
        registry: &ToolRegistry,
        server_id: &str,
        tools: Vec<McpToolDiscoveryInput>,
    ) -> Result<IntegrationView, String> {
        let mut st = self.state.lock().unwrap();
        let out = {
            let rec = st.integrations.get_mut(server_id).ok_or("INTEGRATION_NOT_FOUND")?;
            if rec.kind != IntegrationKind::McpServer {
                return Err("INTEGRATION_NOT_MCP: обнаружение инструментов поддерживается только для mcp_server".into());
            }

            // Remove stale tools not rediscovered.
            let old_ids: Vec<String> = rec.discovered_tools.iter().map(|t| t.namespaced_id.clone()).collect();
            for old_id in old_ids {
                registry.remove_external(&old_id);
            }

            let mut discovered = Vec::new();
            for t in tools {
                if !is_valid_id(&t.name) {
                    return Err(format!("MCP_INVALID_TOOL_NAME: '{}'", t.name));
                }
                if !t.input_schema.is_object() {
                    return Err(format!("MCP_INVALID_SCHEMA: схема '{}' должна быть JSON object", t.name));
                }
                let namespaced_id = format!("mcp.{server_id}.{}", t.name);
                let item = DiscoveredMcpTool {
                    namespaced_id,
                    original_name: t.name,
                    description: Redactor::sanitize(&t.description),
                    input_schema: t.input_schema,
                    required_scopes: t.required_scopes,
                    // Discovery NEVER implies trust.
                    approved: false,
                };
                registry.register(make_mcp_tool_def(&item, server_id, false));
                discovered.push(item);
            }

            rec.discovered_tools = discovered;
            rec.updated_at = now_secs();
            rec.clone()
        };
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T1,
            "mcp_tools_discovered",
            &format!("Discovered {} untrusted MCP tool(s) from '{server_id}' (disabled until approval)", out.discovered_tools.len()),
            &serde_json::json!({ "server_id": server_id, "count": out.discovered_tools.len() }),
            false,
        );
        Ok(to_view(out))
    }

    /// Explicitly approve or revoke a single discovered MCP tool.
    pub fn approve_mcp_tool(
        &self,
        registry: &ToolRegistry,
        server_id: &str,
        namespaced_id: &str,
        approved: bool,
    ) -> Result<IntegrationView, String> {
        let mut st = self.state.lock().unwrap();
        let out = {
            let rec = st.integrations.get_mut(server_id).ok_or("INTEGRATION_NOT_FOUND")?;
            let enabled = rec.enabled;
            let tool = rec
                .discovered_tools
                .iter_mut()
                .find(|t| t.namespaced_id == namespaced_id)
                .ok_or("MCP_TOOL_NOT_FOUND")?;
            tool.approved = approved;
            registry.set_availability(
                namespaced_id,
                if approved && enabled {
                    ToolAvailability::Available
                } else {
                    ToolAvailability::Disabled
                },
            );
            rec.updated_at = now_secs();
            rec.clone()
        };
        save_if_configured(&st);

        AUDIT.record(
            SecurityTier::T2,
            if approved { "mcp_tool_approved" } else { "mcp_tool_revoked" },
            &format!("MCP tool '{namespaced_id}' approved={approved}"),
            &serde_json::json!({ "server_id": server_id, "tool": namespaced_id, "approved": approved }),
            true,
        );
        Ok(to_view(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_integration_starts_disabled_and_mcp_discovery_is_untrusted() {
        let reg = ToolRegistry::with_builtins();
        let mgr = IntegrationManager::new();

        let view = mgr
            .register(RegisterIntegrationInput {
                id: "local_mcp".into(),
                name: "Local MCP".into(),
                kind: IntegrationKind::McpServer,
                endpoint: Some("stdio://local-mcp".into()),
                scopes: vec!["mcp:read".into()],
                rate_limit_per_min: Some(30),
            })
            .unwrap();
        assert!(!view.record.enabled);
        assert_eq!(view.record.status, IntegrationStatus::Disconnected);

        // Discovery registers tool as Disabled + ToolSource::Mcp (NOT trusted)
        let after_disc = mgr
            .discover_mcp_tools(
                &reg,
                "local_mcp",
                vec![McpToolDiscoveryInput {
                    name: "search_docs".into(),
                    description: "Search docs".into(),
                    input_schema: json!({"type": "object", "properties": {}, "additionalProperties": false}),
                    required_scopes: vec!["mcp:read".into()],
                }],
            )
            .unwrap();
        let tool_id = "mcp.local_mcp.search_docs";
        assert!(!after_disc.record.discovered_tools[0].approved);
        let reg_def = reg.get(tool_id).unwrap();
        assert_eq!(reg_def.source, ToolSource::Mcp);
        assert_eq!(reg_def.availability, ToolAvailability::Disabled);

        // Enabling server alone MUST NOT enable unapproved MCP tool
        mgr.set_enabled(&reg, "local_mcp", true).unwrap();
        assert_eq!(mgr.list()[0].record.status, IntegrationStatus::Disconnected);
        assert_eq!(reg.get(tool_id).unwrap().availability, ToolAvailability::Disabled);

        // Explicit approval activates it (still ToolSource::Mcp -> requires approval in PermissionPolicy!)
        mgr.approve_mcp_tool(&reg, "local_mcp", tool_id, true).unwrap();
        assert_eq!(reg.get(tool_id).unwrap().availability, ToolAvailability::Available);

        // Revoking removes tool, clears scopes, and disables integration
        let revoked = mgr.revoke(&reg, "local_mcp").unwrap();
        assert!(!revoked.record.enabled);
        assert!(revoked.record.scopes.is_empty());
        assert!(reg.get(tool_id).is_none());
    }

    #[test]
    fn test_invalid_endpoint_rejected() {
        let mgr = IntegrationManager::new();
        let err = mgr
            .register(RegisterIntegrationInput {
                id: "bad_ep".into(),
                name: "Bad".into(),
                kind: IntegrationKind::RestApi,
                endpoint: Some("http://insecure.example.com".into()),
                scopes: vec![],
                rate_limit_per_min: None,
            })
            .unwrap_err();
        assert!(err.contains("INVALID_ENDPOINT"));
    }
}
