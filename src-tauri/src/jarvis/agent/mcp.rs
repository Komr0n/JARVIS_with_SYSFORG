use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerConfig {
    pub id: String,
    pub name: String,
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolDefinition {
    pub server_id: String,
    pub name: String,
    pub description: String,
    pub input_schema: serde_json::Value,
}

#[derive(Clone)]
pub struct McpManager {
    servers: Arc<Mutex<HashMap<String, McpServerConfig>>>,
    tools: Arc<Mutex<Vec<McpToolDefinition>>>,
}

impl Default for McpManager {
    fn default() -> Self {
        Self::new()
    }
}

impl McpManager {
    pub fn new() -> Self {
        Self {
            servers: Arc::new(Mutex::new(HashMap::new())),
            tools: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Register a new MCP server (e.g. Windows-MCP or filesystem server).
    pub fn register_server(&self, config: McpServerConfig) {
        let mut servers = self.servers.lock().unwrap();
        servers.insert(config.id.clone(), config);
    }

    /// List all configured MCP servers.
    pub fn list_servers(&self) -> Vec<McpServerConfig> {
        let servers = self.servers.lock().unwrap();
        servers.values().cloned().collect()
    }

    /// Register tool definitions discovered from an MCP server.
    pub fn register_tools(&self, server_id: &str, tools: Vec<McpToolDefinition>) {
        let mut all_tools = self.tools.lock().unwrap();
        all_tools.retain(|t| t.server_id != server_id);
        all_tools.extend(tools);
    }

    /// Return all active tools from enabled MCP servers formatted for LLM schema.
    pub fn get_available_tools(&self) -> Vec<McpToolDefinition> {
        let servers = self.servers.lock().unwrap();
        let tools = self.tools.lock().unwrap();

        tools
            .iter()
            .filter(|t| {
                servers
                    .get(&t.server_id)
                    .map(|s| s.enabled)
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_registration() {
        let manager = McpManager::new();
        manager.register_server(McpServerConfig {
            id: "win-mcp".into(),
            name: "Windows MCP".into(),
            command: "windows-mcp.exe".into(),
            args: vec![],
            env: HashMap::new(),
            enabled: true,
        });

        manager.register_tools(
            "win-mcp",
            vec![McpToolDefinition {
                server_id: "win-mcp".into(),
                name: "click_window".into(),
                description: "Click window coordinates".into(),
                input_schema: serde_json::json!({}),
            }],
        );

        assert_eq!(manager.get_available_tools().len(), 1);
    }
}
