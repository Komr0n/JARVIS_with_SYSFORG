use crate::jarvis::tools::RiskLevel;
use serde::{Deserialize, Serialize};

pub const PLUGIN_API_VERSION: &str = "1.0.0";
pub const SANDBOX_LIMITATION_NOTE: &str =
    "Полноценная OS-level sandbox изоляция сторонних плагинов не реализована; защита обеспечивается строгим Tool Registry, Tool Validator, Permission Policy (плагины недоверенные по умолчанию), явными scopes и аудитом.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginExecutionType {
    DeclarativeTool,
    ExternalProcess,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginDependency {
    pub plugin_id: String,
    /// Optional semver major or prefix match (e.g. "1." or "1.0.0").
    #[serde(default)]
    pub version_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginToolManifest {
    pub tool_id: String,
    pub description: String,
    pub input_schema: serde_json::Value,
    #[serde(default)]
    pub required_scopes: Vec<String>,
    #[serde(default = "default_plugin_risk")]
    pub risk_level: RiskLevel,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default = "default_true")]
    pub side_effects: bool,
}

fn default_plugin_risk() -> RiskLevel {
    RiskLevel::R2
}

fn default_timeout_ms() -> u64 {
    15_000
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub api_version: String,
    #[serde(default)]
    pub tools: Vec<PluginToolManifest>,
    #[serde(default)]
    pub required_scopes: Vec<String>,
    #[serde(default)]
    pub dependencies: Vec<PluginDependency>,
    pub execution_type: PluginExecutionType,
    #[serde(default)]
    pub integrity_hash: Option<String>,
}

pub fn parse_semver(ver: &str) -> Option<(u32, u32, u32)> {
    let parts: Vec<&str> = ver.trim().split('.').collect();
    if parts.len() != 3 {
        return None;
    }
    Some((
        parts[0].parse().ok()?,
        parts[1].parse().ok()?,
        parts[2].parse().ok()?,
    ))
}

pub fn is_valid_plugin_id(id: &str) -> bool {
    let t = id.trim();
    !t.is_empty()
        && t.len() <= 64
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn validate_manifest(manifest: &PluginManifest) -> Result<(), String> {
    if !is_valid_plugin_id(&manifest.id) {
        return Err("PLUGIN_INVALID_ID: идентификатор плагина должен содержать только a-z, 0-9, '-' или '_'".into());
    }
    if manifest.name.trim().is_empty() || manifest.name.chars().count() > 120 {
        return Err("PLUGIN_INVALID_NAME: некорректное имя плагина".into());
    }
    if parse_semver(&manifest.version).is_none() {
        return Err(format!(
            "PLUGIN_INVALID_VERSION: ожидается semver MAJOR.MINOR.PATCH, получено '{}'",
            manifest.version
        ));
    }

    let expected_api = parse_semver(PLUGIN_API_VERSION).unwrap();
    let actual_api = parse_semver(&manifest.api_version).ok_or_else(|| {
        format!(
            "PLUGIN_INCOMPATIBLE_API: некорректная версия API '{}'",
            manifest.api_version
        )
    })?;
    if actual_api.0 != expected_api.0 {
        return Err(format!(
            "PLUGIN_INCOMPATIBLE_API: требуется API v{}.x, плагин использует '{}'",
            expected_api.0, manifest.api_version
        ));
    }

    for tool in &manifest.tools {
        if !is_valid_plugin_id(&tool.tool_id) {
            return Err(format!("PLUGIN_INVALID_TOOL_ID: '{}'", tool.tool_id));
        }
        if !tool.input_schema.is_object() {
            return Err(format!(
                "PLUGIN_INVALID_SCHEMA: схема инструмента '{}' должна быть JSON object",
                tool.tool_id
            ));
        }
    }

    Ok(())
}
