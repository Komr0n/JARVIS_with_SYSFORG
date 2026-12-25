use super::contracts::{
    RiskLevel, ToolAvailability, ToolCategory, ToolDefinition, ToolSource, DEFAULT_CONTRACT_VERSION,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct ToolRegistry {
    tools: Arc<RwLock<HashMap<String, ToolDefinition>>>,
}

impl Default for ToolRegistry {
    fn default() -> Self {
        Self::with_builtins()
    }
}

fn builtin_tool(
    tool_id: &str,
    description: &str,
    category: ToolCategory,
    risk_level: RiskLevel,
    required_scopes: &[&str],
    timeout_ms: u64,
    side_effects: bool,
    read_only_follow_up: bool,
    input_schema: serde_json::Value,
) -> ToolDefinition {
    ToolDefinition {
        tool_id: tool_id.to_string(),
        name: tool_id.to_string(),
        description: description.to_string(),
        contract_version: DEFAULT_CONTRACT_VERSION.to_string(),
        input_schema,
        result_type: "json".to_string(),
        category,
        risk_level,
        required_scopes: required_scopes.iter().map(|s| s.to_string()).collect(),
        supports_cancellation: true,
        timeout_ms,
        source: ToolSource::BuiltIn,
        availability: ToolAvailability::Available,
        side_effects,
        read_only_follow_up,
    }
}

impl ToolRegistry {
    pub fn new() -> Self {
        Self {
            tools: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    pub fn with_builtins() -> Self {
        let reg = Self::new();
        for def in default_builtin_tools() {
            reg.register(def);
        }
        reg
    }

    pub fn register(&self, def: ToolDefinition) {
        let mut map = self.tools.write().unwrap();
        map.insert(def.tool_id.clone(), def);
    }

    pub fn get(&self, tool_id: &str) -> Option<ToolDefinition> {
        let map = self.tools.read().unwrap();
        map.get(tool_id).cloned()
    }

    pub fn list(&self) -> Vec<ToolDefinition> {
        let map = self.tools.read().unwrap();
        let mut list: Vec<ToolDefinition> = map.values().cloned().collect();
        list.sort_by(|a, b| a.tool_id.cmp(&b.tool_id));
        list
    }

    pub fn list_available(&self) -> Vec<ToolDefinition> {
        self.list()
            .into_iter()
            .filter(|t| t.availability == ToolAvailability::Available)
            .collect()
    }

    pub fn set_availability(&self, tool_id: &str, availability: ToolAvailability) -> bool {
        let mut map = self.tools.write().unwrap();
        if let Some(t) = map.get_mut(tool_id) {
            t.availability = availability;
            true
        } else {
            false
        }
    }

    /// Unregister only non-builtin tools (plugin / MCP).
    pub fn remove_external(&self, tool_id: &str) -> bool {
        let mut map = self.tools.write().unwrap();
        if matches!(map.get(tool_id).map(|t| t.source), Some(ToolSource::BuiltIn)) {
            return false;
        }
        map.remove(tool_id).is_some()
    }
}

pub fn default_builtin_tools() -> Vec<ToolDefinition> {
    vec![
        // ── UI ───────────────────────────────────────────────────────────────
        builtin_tool(
            "open_app",
            "Открыть мини-программу SysForge в окне",
            ToolCategory::Ui,
            RiskLevel::R1,
            &["ui:window"],
            5_000,
            false,
            false,
            json!({
                "type": "object",
                "properties": {
                    "appId": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "app": { "type": "string", "minLength": 1, "maxLength": 64 }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "close_app",
            "Закрыть открытое окно мини-программы SysForge",
            ToolCategory::Ui,
            RiskLevel::R1,
            &["ui:window"],
            5_000,
            false,
            false,
            json!({
                "type": "object",
                "properties": {
                    "appId": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "app": { "type": "string", "minLength": 1, "maxLength": 64 }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "set_theme",
            "Изменить цветовую тему интерфейса SysForge",
            ToolCategory::Ui,
            RiskLevel::R1,
            &["ui:settings"],
            5_000,
            false,
            false,
            json!({
                "type": "object",
                "properties": {
                    "theme": {
                        "type": "string",
                        "enum": ["terminal-green", "holo-cyan", "light", "dark", "cyber", "crimson", "noir", "amber", "graphite", "emerald", "ice"]
                    }
                },
                "required": ["theme"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "set_background",
            "Изменить фоновый эффект SysForge",
            ToolCategory::Ui,
            RiskLevel::R1,
            &["ui:settings"],
            5_000,
            false,
            false,
            json!({
                "type": "object",
                "properties": {
                    "background": {
                        "type": "string",
                        "enum": ["grid", "matrix", "particles", "none", "gradient", "stars", "nebula", "storm", "circuit", "hexagon", "aurora", "plasma"]
                    }
                },
                "required": ["background"],
                "additionalProperties": false
            }),
        ),
        // ── Browser / Apps ───────────────────────────────────────────────────
        builtin_tool(
            "open_url",
            "Открыть URL в браузере по умолчанию",
            ToolCategory::Browser,
            RiskLevel::R1,
            &["browser:open"],
            5_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "url": { "type": "string", "minLength": 8, "maxLength": 2048 }
                },
                "required": ["url"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "open_system_app",
            "Запустить системное приложение Windows из белого списка",
            ToolCategory::Process,
            RiskLevel::R1,
            &["process:launch_whitelisted"],
            10_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "appId": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "app": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "program": { "type": "string", "minLength": 1, "maxLength": 64 },
                    "displayName": { "type": "string", "maxLength": 128 }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "discover_app",
            "Найти установленную в Windows программу по имени",
            ToolCategory::Diagnostics,
            RiskLevel::R0,
            &["system:read"],
            10_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "minLength": 1, "maxLength": 128 }
                },
                "required": ["query"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "launch_registered_app",
            "Запустить зарегистрированное приложение по проверенному пути",
            ToolCategory::Process,
            RiskLevel::R2,
            &["process:launch_registered"],
            10_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "exePath": { "type": "string", "minLength": 1, "maxLength": 1024 },
                    "displayName": { "type": "string", "minLength": 1, "maxLength": 128 }
                },
                "required": ["exePath", "displayName"],
                "additionalProperties": false
            }),
        ),
        // ── Monitoring / Network ─────────────────────────────────────────────
        builtin_tool(
            "get_system_status",
            "Получить текущее состояние системы: CPU, RAM, диски",
            ToolCategory::Monitoring,
            RiskLevel::R0,
            &["system:read"],
            5_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "get_process_list",
            "Получить список запущенных процессов",
            ToolCategory::Process,
            RiskLevel::R0,
            &["process:read"],
            5_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "ping_host",
            "Выполнить ping до указанного хоста",
            ToolCategory::Network,
            RiskLevel::R0,
            &["network:diagnose"],
            30_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "host": { "type": "string", "minLength": 1, "maxLength": 253 },
                    "count": { "type": "integer", "minimum": 1, "maximum": 20 }
                },
                "required": ["host"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "traceroute_host",
            "Выполнить трассировку маршрута до хоста",
            ToolCategory::Network,
            RiskLevel::R0,
            &["network:diagnose"],
            60_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "host": { "type": "string", "minLength": 1, "maxLength": 253 },
                    "maxHops": { "type": "integer", "minimum": 1, "maximum": 64 }
                },
                "required": ["host"],
                "additionalProperties": false
            }),
        ),
        // ── SysForge Diagnostics & Filesystem ────────────────────────────────
        builtin_tool(
            "jarvis_analyze_disk",
            "Анализ использования диска в рамках разрешённой области",
            ToolCategory::Filesystem,
            RiskLevel::R0,
            &["fs:read"],
            60_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "minLength": 1, "maxLength": 1024 },
                    "depth": { "type": "integer", "minimum": 1, "maximum": 8 }
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "jarvis_find_duplicates",
            "Поиск дубликатов файлов по BLAKE3 в рамках разрешённой области",
            ToolCategory::Filesystem,
            RiskLevel::R0,
            &["fs:read"],
            120_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "minLength": 1, "maxLength": 1024 },
                    "min_size_mb": { "type": "integer", "minimum": 0, "maximum": 10000 }
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "jarvis_audit_startup",
            "Аудит элементов автозагрузки Windows",
            ToolCategory::Diagnostics,
            RiskLevel::R0,
            &["system:read"],
            15_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "jarvis_toggle_startup",
            "Включить или отключить элемент автозагрузки Windows",
            ToolCategory::Security,
            RiskLevel::R2,
            &["startup:write"],
            15_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "item_id": { "type": "string", "minLength": 1, "maxLength": 512 },
                    "enable": { "type": "boolean" }
                },
                "required": ["item_id", "enable"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "jarvis_optimize_processes",
            "Анализ (dry_run=true) или карантин (dry_run=false) фоновых процессов",
            ToolCategory::Process,
            RiskLevel::R0,
            &["process:read"],
            60_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {
                    "dry_run": { "type": "boolean" }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "jarvis_quarantine_process",
            "Поместить процесс в карантин и завершить",
            ToolCategory::Process,
            RiskLevel::R3,
            &["process:terminate"],
            60_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "pid": { "type": "integer", "minimum": 5, "maximum": 4194304 },
                    "wait_seconds": { "type": "integer", "minimum": 0, "maximum": 30 }
                },
                "required": ["pid"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "jarvis_recycle_file",
            "Переместить файл в Корзину (или удалить безвозвратно с T3-подтверждением)",
            ToolCategory::Filesystem,
            RiskLevel::R2,
            &["fs:delete"],
            30_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "minLength": 1, "maxLength": 1024 },
                    "permanent": { "type": "boolean" }
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "delete_file",
            "Удалить файл в рамках разрешённой области (требует T3-подтверждения)",
            ToolCategory::Filesystem,
            RiskLevel::R3,
            &["fs:delete"],
            30_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "minLength": 1, "maxLength": 1024 },
                    "permanent": { "type": "boolean" }
                },
                "required": ["path"],
                "additionalProperties": false
            }),
        ),
        // ── Destructive / System Control ─────────────────────────────────────
        builtin_tool(
            "close_os_app",
            "Закрыть запущенное приложение ОС по имени процесса",
            ToolCategory::Process,
            RiskLevel::R3,
            &["process:terminate"],
            15_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "appName": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "processName": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "name": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "allProcessNames": { "type": "array", "items": { "type": "string" } }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "schedule_close_app",
            "Запланировать закрытие приложения через заданное число минут",
            ToolCategory::Scheduling,
            RiskLevel::R2,
            &["process:terminate", "schedule:write"],
            10_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "appName": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "name": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "delayMinutes": { "type": "number", "minimum": 0.1, "maximum": 1440 }
                },
                "required": ["delayMinutes"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "kill_process",
            "Завершить процесс по PID (требует T3-подтверждения)",
            ToolCategory::Process,
            RiskLevel::R3,
            &["process:terminate"],
            15_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "pid": { "type": "integer", "minimum": 5, "maximum": 4194304 },
                    "target": { "type": "string", "minLength": 1, "maxLength": 256 },
                    "isPid": { "type": "boolean" }
                },
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "lock_screen",
            "Заблокировать экран Windows",
            ToolCategory::Security,
            RiskLevel::R2,
            &["system:lock"],
            5_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        // ── Skills ───────────────────────────────────────────────────────────
        builtin_tool(
            "load_skill",
            "Выполнить сохранённый навык по его ID",
            ToolCategory::Skills,
            RiskLevel::R1,
            &["skills:execute"],
            60_000,
            true,
            false,
            json!({
                "type": "object",
                "properties": {
                    "skillId": { "type": "string", "minLength": 1, "maxLength": 128 },
                    "slots": { "type": "object" },
                    "userConfirmedDestructive": { "type": "boolean" }
                },
                "required": ["skillId"],
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "list_available_skills",
            "Получить список всех доступных навыков",
            ToolCategory::Skills,
            RiskLevel::R0,
            &["skills:read"],
            5_000,
            false,
            true,
            json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        ),
        builtin_tool(
            "propose_new_skill",
            "Предложить создание нового навыка без выполнения системных действий",
            ToolCategory::Skills,
            RiskLevel::R0,
            &["skills:read"],
            5_000,
            false,
            false,
            json!({
                "type": "object",
                "properties": {
                    "requestedAction": { "type": "string", "minLength": 1, "maxLength": 512 },
                    "suggestedSteps": { "type": "array" }
                },
                "required": ["requestedAction", "suggestedSteps"],
                "additionalProperties": false
            }),
        ),
    ]
}
