use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WhitelistApp {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub default_args: Vec<String>,
    pub aliases: Vec<String>,
}

#[derive(Clone)]
pub struct AppLauncher {
    apps: HashMap<String, WhitelistApp>,
}

impl Default for AppLauncher {
    fn default() -> Self {
        Self::with_defaults()
    }
}

impl AppLauncher {
    pub fn with_defaults() -> Self {
        let mut apps = HashMap::new();

        let defaults = vec![
            WhitelistApp {
                id: "calc".into(),
                name: "Calculator".into(),
                executable: "calc.exe".into(),
                default_args: vec![],
                aliases: vec!["калькулятор".into(), "кальк".into(), "calc".into()],
            },
            WhitelistApp {
                id: "notepad".into(),
                name: "Notepad".into(),
                executable: "notepad.exe".into(),
                default_args: vec![],
                aliases: vec!["блокнот".into(), "заметки".into(), "notepad".into()],
            },
            WhitelistApp {
                id: "chrome".into(),
                name: "Google Chrome".into(),
                executable: "chrome.exe".into(),
                default_args: vec![],
                aliases: vec!["хром".into(), "браузер".into(), "chrome".into()],
            },
            WhitelistApp {
                id: "edge".into(),
                name: "Microsoft Edge".into(),
                executable: "msedge.exe".into(),
                default_args: vec![],
                aliases: vec!["эдж".into(), "edge".into()],
            },
            WhitelistApp {
                id: "explorer".into(),
                name: "File Explorer".into(),
                executable: "explorer.exe".into(),
                default_args: vec![],
                aliases: vec!["проводник".into(), "файлы".into(), "explorer".into()],
            },
            WhitelistApp {
                id: "code".into(),
                name: "Visual Studio Code".into(),
                executable: "code.cmd".into(),
                default_args: vec![],
                aliases: vec!["код".into(), "vscode".into(), "vs code".into()],
            },
            WhitelistApp {
                id: "terminal".into(),
                name: "PowerShell".into(),
                executable: "powershell.exe".into(),
                default_args: vec![],
                aliases: vec!["терминал".into(), "консоль".into(), "powershell".into()],
            },
            WhitelistApp {
                id: "taskmgr".into(),
                name: "Task Manager".into(),
                executable: "taskmgr.exe".into(),
                default_args: vec![],
                aliases: vec!["диспетчер задач".into(), "процессы".into(), "taskmgr".into()],
            },
        ];

        for app in defaults {
            apps.insert(app.id.clone(), app);
        }

        Self { apps }
    }

    /// Load or synchronize whitelist from `jarvis-apps.json` file.
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> Self {
        if let Ok(content) = fs::read_to_string(path.as_ref()) {
            if let Ok(list) = serde_json::from_str::<Vec<WhitelistApp>>(&content) {
                let mut map = HashMap::new();
                for app in list {
                    map.insert(app.id.clone(), app);
                }
                return Self { apps: map };
            }
        }
        Self::with_defaults()
    }

    /// Resolve an application query (by id or alias) to its whitelisted executable.
    pub fn resolve_app(&self, query: &str) -> Option<&WhitelistApp> {
        let q = query.trim().to_lowercase();
        // Exact ID match
        if let Some(app) = self.apps.get(&q) {
            return Some(app);
        }

        // Alias match
        for app in self.apps.values() {
            if app.aliases.iter().any(|a| a.to_lowercase() == q || q.contains(a)) {
                return Some(app);
            }
        }

        None
    }

    /// Save current whitelist to `jarvis-apps.json` file.
    pub fn save_to_file<P: AsRef<Path>>(&self, path: P) -> Result<(), String> {
        let list: Vec<WhitelistApp> = self.apps.values().cloned().collect();
        let json = serde_json::to_string_pretty(&list)
            .map_err(|e| format!("Failed to serialize apps whitelist: {}", e))?;
        fs::write(path.as_ref(), json)
            .map_err(|e| format!("Failed to write jarvis-apps.json: {}", e))
    }

    pub fn list_apps(&self) -> Vec<WhitelistApp> {
        self.apps.values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_whitelist_apps() {
        let launcher = AppLauncher::with_defaults();
        assert!(launcher.resolve_app("calc").is_some());
        assert!(launcher.resolve_app("калькулятор").is_some());
        assert!(launcher.resolve_app("хром").is_some());
        assert!(launcher.resolve_app("unknown_malicious_app.exe").is_none());
    }
}
