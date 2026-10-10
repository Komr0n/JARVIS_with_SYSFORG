use super::PlatformApi;
use std::process::Command;

pub struct WindowsPlatformApi;

impl WindowsPlatformApi {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsPlatformApi {
    fn default() -> Self {
        Self::new()
    }
}

impl PlatformApi for WindowsPlatformApi {
    fn launch_app(&self, path: &str, args: &[String]) -> Result<u32, String> {
        let mut cmd = Command::new(path);
        for a in args {
            cmd.arg(a);
        }

        let child = cmd
            .spawn()
            .map_err(|e| format!("Failed to spawn process '{}': {}", path, e))?;

        Ok(child.id())
    }

    fn is_process_running(&self, process_name: &str) -> bool {
        let lower = process_name.to_lowercase();
        let mut sys = sysinfo::System::new();
        sys.refresh_processes();
        sys.processes()
            .values()
            .any(|p| p.name().to_lowercase().contains(&lower))
    }

    fn kill_process(&self, pid: u32) -> Result<(), String> {
        let status = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .status()
            .map_err(|e| format!("Failed to invoke taskkill: {}", e))?;

        if status.success() {
            Ok(())
        } else {
            Err(format!("taskkill returned exit code {:?}", status.code()))
        }
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return Err("Only http/https URLs are permitted".into());
        }

        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map_err(|e| format!("Failed to open URL in browser: {}", e))?;

        Ok(())
    }

    fn reveal_path(&self, path: &str) -> Result<(), String> {
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Failed to open explorer on path: {}", e))?;

        Ok(())
    }

    fn platform_name(&self) -> &'static str {
        "windows"
    }
}
