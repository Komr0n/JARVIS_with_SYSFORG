use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const DEFAULT_CONTRACT_VERSION: &str = "1.0.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RiskLevel {
    /// Safe read-only operation within scope
    R0,
    /// Limited diagnostics / reversible UI change
    R1,
    /// Reversible state change / write / recycle
    R2,
    /// Sensitive change: terminate/quarantine process, permanent delete
    R3,
    /// High risk: mass destructive operations or system protection changes
    R4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolSource {
    BuiltIn,
    Plugin,
    Mcp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    TrustedInternal,
    UntrustedData,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolAvailability {
    Available,
    Disabled,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCategory {
    Filesystem,
    Process,
    Terminal,
    Network,
    Monitoring,
    Diagnostics,
    Browser,
    Memory,
    Communication,
    Scheduling,
    Integrations,
    Developer,
    Security,
    Ui,
    Skills,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub tool_id: String,
    pub name: String,
    pub description: String,
    pub contract_version: String,
    pub input_schema: serde_json::Value,
    pub result_type: String,
    pub category: ToolCategory,
    pub risk_level: RiskLevel,
    pub required_scopes: Vec<String>,
    pub supports_cancellation: bool,
    pub timeout_ms: u64,
    pub source: ToolSource,
    pub availability: ToolAvailability,
    pub side_effects: bool,
    pub read_only_follow_up: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub tool_id: String,
    #[serde(default)]
    pub arguments: serde_json::Value,
    pub call_id: String,
    pub task_id: String,
    pub session_id: String,
    pub requested_by: String,
    #[serde(default = "default_contract_version")]
    pub contract_version: String,
}

fn default_contract_version() -> String {
    DEFAULT_CONTRACT_VERSION.to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolErrorCode {
    UnknownTool,
    IncompatibleVersion,
    ToolUnavailable,
    SchemaValidation,
    DomainValidation,
    PermissionDenied,
    ApprovalRequired,
    ApprovalExpired,
    ApprovalReplay,
    ApprovalMismatch,
    ExecutionFailed,
    Timeout,
    Cancelled,
    ResourceLimit,
    NotSupported,
}

impl ToolErrorCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            ToolErrorCode::UnknownTool => "UNKNOWN_TOOL",
            ToolErrorCode::IncompatibleVersion => "INCOMPATIBLE_VERSION",
            ToolErrorCode::ToolUnavailable => "TOOL_UNAVAILABLE",
            ToolErrorCode::SchemaValidation => "SCHEMA_VALIDATION",
            ToolErrorCode::DomainValidation => "DOMAIN_VALIDATION",
            ToolErrorCode::PermissionDenied => "PERMISSION_DENIED",
            ToolErrorCode::ApprovalRequired => "APPROVAL_REQUIRED",
            ToolErrorCode::ApprovalExpired => "APPROVAL_EXPIRED",
            ToolErrorCode::ApprovalReplay => "APPROVAL_REPLAY",
            ToolErrorCode::ApprovalMismatch => "APPROVAL_MISMATCH",
            ToolErrorCode::ExecutionFailed => "EXECUTION_FAILED",
            ToolErrorCode::Timeout => "TIMEOUT",
            ToolErrorCode::Cancelled => "CANCELLED",
            ToolErrorCode::ResourceLimit => "RESOURCE_LIMIT",
            ToolErrorCode::NotSupported => "NOT_SUPPORTED",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolError {
    pub code: ToolErrorCode,
    pub message: String,
    pub retryable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolResultStatus {
    Success,
    Denied,
    ConfirmationRequired,
    ValidationError,
    Timeout,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    pub call_id: String,
    pub task_id: String,
    pub tool_id: String,
    pub status: ToolResultStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ToolError>,
    pub started_at_ms: u64,
    pub finished_at_ms: u64,
    pub duration_ms: u64,
    pub side_effects: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit_record_id: Option<u64>,
    pub source: ToolSource,
    pub trust_level: TrustLevel,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub tool_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<ToolError>,
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}
