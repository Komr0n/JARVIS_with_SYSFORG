use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubagentRoleId {
    Researcher,
    Developer,
    SystemAdministrator,
    NetworkEngineer,
    SecurityAnalyst,
}

impl SubagentRoleId {
    pub fn as_str(&self) -> &'static str {
        match self {
            SubagentRoleId::Researcher => "researcher",
            SubagentRoleId::Developer => "developer",
            SubagentRoleId::SystemAdministrator => "system_administrator",
            SubagentRoleId::NetworkEngineer => "network_engineer",
            SubagentRoleId::SecurityAnalyst => "security_analyst",
        }
    }

    pub fn requester_id(&self) -> String {
        format!("subagent:{}", self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleProfile {
    pub role_id: SubagentRoleId,
    pub display_name: String,
    pub description: String,
    pub allowed_tools: Vec<String>,
    pub allowed_scopes: Vec<String>,
    pub max_tool_calls: usize,
    /// By default 0: subagents cannot spawn child subagents without explicit policy change.
    pub max_delegation_depth: u32,
    pub timeout_ms: u64,
    /// Always false: subagents can never self-approve sensitive actions.
    pub can_self_approve: bool,
}

pub fn builtin_role_profiles() -> Vec<RoleProfile> {
    vec![
        RoleProfile {
            role_id: SubagentRoleId::Researcher,
            display_name: "Researcher".into(),
            description: "Исследование и сопоставление источников (read-only).".into(),
            allowed_tools: vec![
                "get_system_status".into(),
                "list_available_skills".into(),
                "discover_app".into(),
            ],
            allowed_scopes: vec!["system:read".into(), "skills:read".into()],
            max_tool_calls: 6,
            max_delegation_depth: 0,
            timeout_ms: 30_000,
            can_self_approve: false,
        },
        RoleProfile {
            role_id: SubagentRoleId::Developer,
            display_name: "Developer".into(),
            description: "Анализ кода, диагностика и проверки (без разрушительных действий).".into(),
            allowed_tools: vec![
                "get_system_status".into(),
                "get_process_list".into(),
                "list_available_skills".into(),
                "discover_app".into(),
                "jarvis_analyze_disk".into(),
                "jarvis_find_duplicates".into(),
            ],
            allowed_scopes: vec![
                "system:read".into(),
                "process:read".into(),
                "skills:read".into(),
                "fs:read".into(),
            ],
            max_tool_calls: 8,
            max_delegation_depth: 0,
            timeout_ms: 60_000,
            can_self_approve: false,
        },
        RoleProfile {
            role_id: SubagentRoleId::SystemAdministrator,
            display_name: "System Administrator".into(),
            description: "Диагностика ОС, процессов, автозагрузки и диска.".into(),
            allowed_tools: vec![
                "get_system_status".into(),
                "get_process_list".into(),
                "jarvis_audit_startup".into(),
                "jarvis_analyze_disk".into(),
                "jarvis_find_duplicates".into(),
                "jarvis_optimize_processes".into(),
            ],
            allowed_scopes: vec![
                "system:read".into(),
                "process:read".into(),
                "fs:read".into(),
            ],
            max_tool_calls: 8,
            max_delegation_depth: 0,
            timeout_ms: 60_000,
            can_self_approve: false,
        },
        RoleProfile {
            role_id: SubagentRoleId::NetworkEngineer,
            display_name: "Network Engineer".into(),
            description: "Сетевой анализ и диагностика доступности.".into(),
            allowed_tools: vec![
                "ping_host".into(),
                "traceroute_host".into(),
                "get_system_status".into(),
            ],
            allowed_scopes: vec!["network:diagnose".into(), "system:read".into()],
            max_tool_calls: 6,
            max_delegation_depth: 0,
            timeout_ms: 60_000,
            can_self_approve: false,
        },
        RoleProfile {
            role_id: SubagentRoleId::SecurityAnalyst,
            display_name: "Security Analyst".into(),
            description: "Проверка конфигураций, процессов и автозагрузки (read-only).".into(),
            allowed_tools: vec![
                "jarvis_audit_startup".into(),
                "get_process_list".into(),
                "jarvis_find_duplicates".into(),
                "get_system_status".into(),
                "ping_host".into(),
            ],
            allowed_scopes: vec![
                "system:read".into(),
                "process:read".into(),
                "fs:read".into(),
                "network:diagnose".into(),
            ],
            max_tool_calls: 8,
            max_delegation_depth: 0,
            timeout_ms: 60_000,
            can_self_approve: false,
        },
    ]
}

pub fn get_role_profile(role_id: SubagentRoleId) -> RoleProfile {
    builtin_role_profiles()
        .into_iter()
        .find(|r| r.role_id == role_id)
        .expect("all SubagentRoleId variants have builtin profiles")
}
