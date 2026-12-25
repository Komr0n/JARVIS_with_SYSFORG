use super::contracts::{
    ToolAvailability, ToolCall, ToolDefinition, ToolError, ToolErrorCode,
};
use super::registry::ToolRegistry;
use serde_json::Value;

pub const MAX_ARGS_BYTES: usize = 65_536;

fn err(code: ToolErrorCode, msg: impl Into<String>) -> ToolError {
    ToolError {
        code,
        message: msg.into(),
        retryable: false,
    }
}

fn major_version(ver: &str) -> Option<u32> {
    ver.trim().split('.').next()?.parse::<u32>().ok()
}

pub fn validate_call(registry: &ToolRegistry, call: &ToolCall) -> Result<ToolDefinition, ToolError> {
    let def = registry.get(&call.tool_id).ok_or_else(|| {
        err(
            ToolErrorCode::UnknownTool,
            format!("Инструмент '{}' не зарегистрирован в Tool Registry", call.tool_id),
        )
    })?;

    if def.availability != ToolAvailability::Available {
        return Err(err(
            ToolErrorCode::ToolUnavailable,
            format!("Инструмент '{}' недоступен ({:?})", def.tool_id, def.availability),
        ));
    }

    let expected_major = major_version(&def.contract_version);
    let actual_major = major_version(&call.contract_version);
    if expected_major.is_none() || expected_major != actual_major {
        return Err(err(
            ToolErrorCode::IncompatibleVersion,
            format!(
                "Несовместимая версия контракта для '{}': ожидается '{}', получено '{}'",
                def.tool_id, def.contract_version, call.contract_version
            ),
        ));
    }

    let serialized_len = serde_json::to_vec(&call.arguments)
        .map(|b| b.len())
        .unwrap_or(usize::MAX);
    if serialized_len > MAX_ARGS_BYTES {
        return Err(err(
            ToolErrorCode::ResourceLimit,
            format!("Размер аргументов превысил лимит {} байт", MAX_ARGS_BYTES),
        ));
    }

    validate_schema(&def.input_schema, &call.arguments, "$")?;
    validate_domain_constraints(&def.tool_id, &call.arguments)?;

    Ok(def)
}

fn validate_schema(schema: &Value, value: &Value, path: &str) -> Result<(), ToolError> {
    let Some(schema_obj) = schema.as_object() else {
        return Ok(());
    };

    if let Some(expected_type) = schema_obj.get("type").and_then(|v| v.as_str()) {
        match expected_type {
            "object" => {
                let Some(obj) = value.as_object() else {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: ожидается object", path),
                    ));
                };

                if let Some(required) = schema_obj.get("required").and_then(|v| v.as_array()) {
                    for req in required {
                        if let Some(key) = req.as_str() {
                            match obj.get(key) {
                                None | Some(Value::Null) => {
                                    return Err(err(
                                        ToolErrorCode::SchemaValidation,
                                        format!("{}.{}: обязательное поле отсутствует", path, key),
                                    ));
                                }
                                Some(_) => {}
                            }
                        }
                    }
                }

                let props = schema_obj.get("properties").and_then(|v| v.as_object());
                let disallow_extra = schema_obj
                    .get("additionalProperties")
                    .and_then(|v| v.as_bool())
                    == Some(false);

                for (k, v) in obj {
                    if let Some(p_map) = props {
                        if let Some(prop_schema) = p_map.get(k) {
                            validate_schema(prop_schema, v, &format!("{}.{}", path, k))?;
                        } else if disallow_extra {
                            return Err(err(
                                ToolErrorCode::SchemaValidation,
                                format!("{}.{}: недопустимый аргумент", path, k),
                            ));
                        }
                    }
                }
            }
            "string" => {
                let Some(s) = value.as_str() else {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: ожидается string", path),
                    ));
                };
                if let Some(min_len) = schema_obj.get("minLength").and_then(|v| v.as_u64()) {
                    if (s.chars().count() as u64) < min_len {
                        return Err(err(
                            ToolErrorCode::SchemaValidation,
                            format!("{}: минимальная длина строки {}", path, min_len),
                        ));
                    }
                }
                if let Some(max_len) = schema_obj.get("maxLength").and_then(|v| v.as_u64()) {
                    if (s.chars().count() as u64) > max_len {
                        return Err(err(
                            ToolErrorCode::SchemaValidation,
                            format!("{}: максимальная длина строки {}", path, max_len),
                        ));
                    }
                }
            }
            "boolean" => {
                if !value.is_boolean() {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: ожидается boolean", path),
                    ));
                }
            }
            "integer" => {
                let Some(n) = value.as_i64() else {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: ожидается integer", path),
                    ));
                };
                if let Some(min) = schema_obj.get("minimum").and_then(|v| v.as_f64()) {
                    if (n as f64) < min {
                        return Err(err(
                            ToolErrorCode::SchemaValidation,
                            format!("{}: значение должно быть >= {}", path, min),
                        ));
                    }
                }
                if let Some(max) = schema_obj.get("maximum").and_then(|v| v.as_f64()) {
                    if (n as f64) > max {
                        return Err(err(
                            ToolErrorCode::SchemaValidation,
                            format!("{}: значение должно быть <= {}", path, max),
                        ));
                    }
                }
            }
            "number" => {
                let Some(n) = value.as_f64() else {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: ожидается number", path),
                    ));
                };
                if !n.is_finite() {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: число должно быть конечным", path),
                    ));
                }
                if let Some(min) = schema_obj.get("minimum").and_then(|v| v.as_f64()) {
                    if n < min {
                        return Err(err(
                            ToolErrorCode::SchemaValidation,
                            format!("{}: значение должно быть >= {}", path, min),
                        ));
                    }
                }
                if let Some(max) = schema_obj.get("maximum").and_then(|v| v.as_f64()) {
                    if n > max {
                        return Err(err(
                            ToolErrorCode::SchemaValidation,
                            format!("{}: значение должно быть <= {}", path, max),
                        ));
                    }
                }
            }
            "array" => {
                let Some(arr) = value.as_array() else {
                    return Err(err(
                        ToolErrorCode::SchemaValidation,
                        format!("{}: ожидается array", path),
                    ));
                };
                if let Some(item_schema) = schema_obj.get("items") {
                    for (idx, item) in arr.iter().enumerate() {
                        validate_schema(item_schema, item, &format!("{}[{}]", path, idx))?;
                    }
                }
            }
            _ => {}
        }
    }

    if let Some(allowed) = schema_obj.get("enum").and_then(|v| v.as_array()) {
        if !allowed.iter().any(|candidate| candidate == value) {
            return Err(err(
                ToolErrorCode::SchemaValidation,
                format!("{}: значение не входит в допустимый enum", path),
            ));
        }
    }

    Ok(())
}

fn validate_safe_host(host: &str) -> Result<(), ToolError> {
    let trimmed = host.trim();
    if trimmed.is_empty() || trimmed.len() > 253 {
        return Err(err(ToolErrorCode::DomainValidation, "Некорректная длина хоста"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == ':')
    {
        return Err(err(
            ToolErrorCode::DomainValidation,
            "Хост содержит недопустимые символы",
        ));
    }
    Ok(())
}

fn validate_domain_constraints(tool_id: &str, args: &Value) -> Result<(), ToolError> {
    match tool_id {
        "open_url" => {
            let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
            if (!url.starts_with("http://") && !url.starts_with("https://"))
                || url.chars().any(|c| c.is_control())
            {
                return Err(err(
                    ToolErrorCode::DomainValidation,
                    "URL должен начинаться с http:// или https:// и не содержать управляющих символов",
                ));
            }
        }
        "ping_host" | "traceroute_host" => {
            let host = args.get("host").and_then(|v| v.as_str()).unwrap_or("");
            validate_safe_host(host)?;
        }
        "jarvis_toggle_startup" => {
            let item_id = args.get("item_id").and_then(|v| v.as_str()).unwrap_or("");
            let valid_prefix = item_id.starts_with("HKCU\\Run:")
                || item_id.starts_with("HKLM\\Run:")
                || item_id.starts_with("Folder:");
            if !valid_prefix {
                return Err(err(
                    ToolErrorCode::DomainValidation,
                    "Некорректный формат item_id для автозагрузки",
                ));
            }
        }
        "jarvis_quarantine_process" => {
            let pid = args.get("pid").and_then(|v| v.as_u64()).unwrap_or(0);
            if pid <= 4 {
                return Err(err(
                    ToolErrorCode::DomainValidation,
                    "Нельзя затрагивать системный процесс (PID <= 4)",
                ));
            }
        }
        "jarvis_recycle_file" | "delete_file" | "jarvis_analyze_disk" | "jarvis_find_duplicates" => {
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            if path.trim().is_empty() || path.contains('\0') {
                return Err(err(
                    ToolErrorCode::DomainValidation,
                    "Путь не может быть пустым или содержать NUL",
                ));
            }
        }
        "kill_process" => {
            let has_pid = args.get("pid").and_then(|v| v.as_u64()).is_some();
            let has_target = args.get("target").and_then(|v| v.as_str()).map(|s| !s.trim().is_empty()).unwrap_or(false);
            if !has_pid && !has_target {
                return Err(err(
                    ToolErrorCode::DomainValidation,
                    "Необходимо указать pid или target",
                ));
            }
            if let Some(pid) = args.get("pid").and_then(|v| v.as_u64()) {
                if pid <= 4 {
                    return Err(err(
                        ToolErrorCode::DomainValidation,
                        "Нельзя завершать системный процесс (PID <= 4)",
                    ));
                }
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jarvis::tools::contracts::DEFAULT_CONTRACT_VERSION;
    use serde_json::json;

    fn make_call(tool_id: &str, args: Value) -> ToolCall {
        ToolCall {
            tool_id: tool_id.to_string(),
            arguments: args,
            call_id: "c1".into(),
            task_id: "t1".into(),
            session_id: "s1".into(),
            requested_by: "agent".into(),
            contract_version: DEFAULT_CONTRACT_VERSION.into(),
        }
    }

    #[test]
    fn test_valid_and_unknown_tool() {
        let reg = ToolRegistry::with_builtins();
        assert!(validate_call(&reg, &make_call("get_system_status", json!({}))).is_ok());

        let unknown = validate_call(&reg, &make_call("ghost_tool", json!({}))).unwrap_err();
        assert_eq!(unknown.code, ToolErrorCode::UnknownTool);
    }

    #[test]
    fn test_incompatible_version_and_extra_args_rejected() {
        let reg = ToolRegistry::with_builtins();
        let mut call = make_call("get_system_status", json!({}));
        call.contract_version = "2.0.0".into();
        assert_eq!(
            validate_call(&reg, &call).unwrap_err().code,
            ToolErrorCode::IncompatibleVersion
        );

        let extra = validate_call(&reg, &make_call("get_system_status", json!({"evil": 1}))).unwrap_err();
        assert_eq!(extra.code, ToolErrorCode::SchemaValidation);
    }

    #[test]
    fn test_required_fields_types_and_domain_rules() {
        let reg = ToolRegistry::with_builtins();
        assert_eq!(
            validate_call(&reg, &make_call("ping_host", json!({}))).unwrap_err().code,
            ToolErrorCode::SchemaValidation
        );
        assert_eq!(
            validate_call(&reg, &make_call("ping_host", json!({"host": "8.8.8.8; rm -rf /"}))).unwrap_err().code,
            ToolErrorCode::DomainValidation
        );
        assert_eq!(
            validate_call(&reg, &make_call("open_url", json!({"url": "javascript:alert(1)"}))).unwrap_err().code,
            ToolErrorCode::DomainValidation
        );
        assert_eq!(
            validate_call(&reg, &make_call("jarvis_quarantine_process", json!({"pid": 4}))).unwrap_err().code,
            ToolErrorCode::SchemaValidation
        );
        assert!(validate_call(&reg, &make_call("ping_host", json!({"host": "1.1.1.1", "count": 4}))).is_ok());
    }

    #[test]
    fn test_disabled_tool_rejected() {
        let reg = ToolRegistry::with_builtins();
        assert!(reg.set_availability("ping_host", ToolAvailability::Disabled));
        assert_eq!(
            validate_call(&reg, &make_call("ping_host", json!({"host": "1.1.1.1"}))).unwrap_err().code,
            ToolErrorCode::ToolUnavailable
        );
    }
}
