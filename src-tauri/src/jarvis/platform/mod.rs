pub mod windows;

pub use windows::WindowsPlatformApi;

/// Cross-platform abstraction trait for OS-specific operations
/// (Windows now; macOS and Linux in Stage 7).
pub trait PlatformApi: Send + Sync {
    /// Launch an application with arguments
    fn launch_app(&self, path: &str, args: &[String]) -> Result<u32, String>;

    /// Check if a process with given name is currently active
    fn is_process_running(&self, process_name: &str) -> bool;

    /// Terminate a process by PID (requires T3 permission)
    fn kill_process(&self, pid: u32) -> Result<(), String>;

    /// Open a URL or URI in default browser
    fn open_url(&self, url: &str) -> Result<(), String>;

    /// Open a path in system file manager (Explorer / Finder / Nautilus)
    fn reveal_path(&self, path: &str) -> Result<(), String>;

    /// Retrieve OS-specific name
    fn platform_name(&self) -> &'static str;
}

/// Factory function to return current platform implementation
pub fn get_platform() -> Box<dyn PlatformApi> {
    Box::new(WindowsPlatformApi::new())
}
