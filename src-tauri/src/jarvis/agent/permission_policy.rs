use super::guard::SecurityTier;
use crate::jarvis::tools::{RiskLevel, ToolDefinition, ToolSource};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    Allow { tier: SecurityTier },
    RequireApproval { tier: SecurityTier, reason: String },
    Deny { code: &'static str, reason: String },
}

pub fn effective_risk(def: &ToolDefinition, args: &Value) -> RiskLevel {
    match def.tool_id.as_str() {
        "jarvis_recycle_file" | "delete_file" => {
            if args.get("permanent").and_then(|v| v.as_bool()).unwrap_or(false) {
                RiskLevel::R3
            } else if def.tool_id == "delete_file" {
                RiskLevel::R3
            } else {
                RiskLevel::R2
            }
        }
        "jarvis_optimize_processes" => {
            if args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(true) {
                RiskLevel::R0
            } else {
                RiskLevel::R3
            }
        }
        _ => def.risk_level,
    }
}

pub fn risk_to_tier(risk: RiskLevel) -> SecurityTier {
    match risk {
        RiskLevel::R0 => SecurityTier::T0,
        RiskLevel::R1 => SecurityTier::T1,
        RiskLevel::R2 => SecurityTier::T2,
        RiskLevel::R3 | RiskLevel::R4 => SecurityTier::T3,
    }
}

/// Evaluate whether `requested_by` may run `def` with `args`.
/// - External sources (`Plugin`, `Mcp`) are untrusted by default and ALWAYS require approval.
/// - Subagents cannot self-approve sensitive actions.
/// - R4 actions are denied by default.
pub fn evaluate(def: &ToolDefinition, args: &Value, requested_by: &str) -> PolicyDecision {
    let risk = effective_risk(def, args);
    let tier = risk_to_tier(risk);
    let initiator = requested_by.trim().to_lowercase();

    if risk == RiskLevel::R4 {
        return PolicyDecision::Deny {
            code: "RISK_R4_BLOCKED",
            reason: format!(
                "Действие '{}' имеет критический риск R4 и заблокировано политикой по умолчанию.",
                def.tool_id
            ),
        };
    }

    // Untrusted external tools (Plugin / MCP) never execute silently without explicit approval.
    if matches!(def.source, ToolSource::Plugin | ToolSource::Mcp) {
        let escalated_tier = if tier == SecurityTier::T3 {
            SecurityTier::T3
        } else {
            SecurityTier::T2
        };
        return PolicyDecision::RequireApproval {
            tier: escalated_tier,
            reason: format!(
                "Внешний инструмент '{}' ({:?}) считается недоверенным и требует явного подтверждения.",
                def.tool_id, def.source
            ),
        };
    }

    // Subagents/plugins/mcp initiators can only auto-run R0/R1 built-in tools.
    let is_restricted_initiator = initiator.starts_with("subagent:")
        || initiator.starts_with("plugin:")
        || initiator.starts_with("mcp:");

    if is_restricted_initiator && risk >= RiskLevel::R2 {
        return PolicyDecision::RequireApproval {
            tier,
            reason: format!(
                "Инициатор '{}' не может автоматически выполнять действие '{}' уровня {:?}.",
                requested_by, def.tool_id, risk
            ),
        };
    }

    match risk {
        RiskLevel::R0 | RiskLevel::R1 => PolicyDecision::Allow { tier },
        RiskLevel::R2 => PolicyDecision::RequireApproval {
            tier: SecurityTier::T2,
            reason: format!(
                "Действие с изменением состояния '{}' (R2/T2) требует подтверждения кликом.",
                def.tool_id
            ),
        },
        RiskLevel::R3 => PolicyDecision::RequireApproval {
            tier: SecurityTier::T3,
            reason: format!(
                "КРИТИЧЕСКОЕ ДЕЙСТВИЕ '{}' (R3/T3) требует двойного подтверждения кликом.",
                def.tool_id
            ),
        },
        RiskLevel::R4 => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jarvis::tools::registry::ToolRegistry;
    use crate::jarvis::tools::ToolAvailability;
    use serde_json::json;

    #[test]
    fn test_policy_allows_r0_r1_and_requires_approval_for_r2_r3() {
        let reg = ToolRegistry::with_builtins();
        let status = reg.get("get_system_status").unwrap();
        assert_eq!(
            evaluate(&status, &json!({}), "agent"),
            PolicyDecision::Allow { tier: SecurityTier::T0 }
        );

        let recycle = reg.get("jarvis_recycle_file").unwrap();
        assert!(matches!(
            evaluate(&recycle, &json!({"path": "a.txt", "permanent": false}), "agent"),
            PolicyDecision::RequireApproval { tier: SecurityTier::T2, .. }
        ));
        assert!(matches!(
            evaluate(&recycle, &json!({"path": "a.txt", "permanent": true}), "agent"),
            PolicyDecision::RequireApproval { tier: SecurityTier::T3, .. }
        ));

        let opt = reg.get("jarvis_optimize_processes").unwrap();
        assert_eq!(
            evaluate(&opt, &json!({"dry_run": true}), "agent"),
            PolicyDecision::Allow { tier: SecurityTier::T0 }
        );
        assert!(matches!(
            evaluate(&opt, &json!({"dry_run": false}), "agent"),
            PolicyDecision::RequireApproval { tier: SecurityTier::T3, .. }
        ));
    }

    #[test]
    fn test_mcp_plugin_and_subagent_cannot_bypass_policy() {
        let reg = ToolRegistry::with_builtins();
        let mut mcp_tool = reg.get("get_system_status").unwrap();
        mcp_tool.tool_id = "mcp_read".into();
        mcp_tool.source = ToolSource::Mcp;
        mcp_tool.risk_level = RiskLevel::R0;
        mcp_tool.availability = ToolAvailability::Available;

        // Even R0 MCP tool requires approval because external sources are untrusted
        assert!(matches!(
            evaluate(&mcp_tool, &json!({}), "agent"),
            PolicyDecision::RequireApproval { tier: SecurityTier::T2, .. }
        ));

        // Subagent cannot auto-run R2/R3
        let toggle = reg.get("jarvis_toggle_startup").unwrap();
        assert!(matches!(
            evaluate(&toggle, &json!({"item_id": "HKCU\\Run:Test", "enable": false}), "subagent:sysadmin"),
            PolicyDecision::RequireApproval { tier: SecurityTier::T2, .. }
        ));
    }
}
