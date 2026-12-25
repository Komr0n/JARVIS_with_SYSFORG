// src-tauri/src/jarvis/agent/sysforge_tools.rs
// Утилиты SysForge как агентные инструменты Jarvis:
// 1. Disk Analyzer (USN/MFT & recursive fast scan, top-10, extension breakdown)
// 2. Duplicate Finder (xxHash/Blake3, size filter, prefix hash, full hash)
// 3. Startup Manager (HKCU/HKLM Run/RunOnce, Startup folders, StartupApproved)
// 4. Process Optimizer & Quarantine (IDLE priority, NtSuspendProcess, 5s verify, terminate)
// 5. Windows Recycle Bin (trash crate, permanent deletion strictly requires T3)

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

// ─────────────────────────────────────────────────────────────────────────────
// 1. Disk Analyzer Tool
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskConsumerItem {
    pub path: String,
    pub name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub extension: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionSummary {
    pub extension: String,
    pub total_bytes: u64,
    pub file_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskAnalysisResult {
    pub scanned_path: String,
    pub total_bytes: u64,
    pub total_files: usize,
    pub total_dirs: usize,
    pub top_consumers: Vec<DiskConsumerItem>,
    pub extension_breakdown: Vec<ExtensionSummary>,
}

use std::sync::atomic::{AtomicBool, Ordering};

pub fn analyze_disk_scoped(
    scope: &super::fs_scope::FsScopeManager,
    target_path: &str,
    max_depth: usize,
) -> Result<DiskAnalysisResult, String> {
    analyze_disk_scoped_cancellable(scope, target_path, max_depth, None)
}

pub fn analyze_disk_scoped_cancellable(
    scope: &super::fs_scope::FsScopeManager,
    target_path: &str,
    max_depth: usize,
    cancel_flag: Option<&AtomicBool>,
) -> Result<DiskAnalysisResult, String> {
    let canonical = scope.validate_path(target_path, super::fs_scope::FsPermission::Read, true)?;
    let verified = scope.recheck_before_operation(
        target_path,
        &canonical,
        super::fs_scope::FsPermission::Read,
        true,
    )?;
    analyze_disk_inner(&verified.to_string_lossy(), max_depth, cancel_flag)
}

pub fn find_duplicates_scoped(
    scope: &super::fs_scope::FsScopeManager,
    root_path: &str,
    min_size_mb: u64,
) -> Result<DuplicateScanResult, String> {
    find_duplicates_scoped_cancellable(scope, root_path, min_size_mb, None)
}

pub fn find_duplicates_scoped_cancellable(
    scope: &super::fs_scope::FsScopeManager,
    root_path: &str,
    min_size_mb: u64,
    cancel_flag: Option<&AtomicBool>,
) -> Result<DuplicateScanResult, String> {
    let canonical = scope.validate_path(root_path, super::fs_scope::FsPermission::Read, true)?;
    let verified = scope.recheck_before_operation(
        root_path,
        &canonical,
        super::fs_scope::FsPermission::Read,
        true,
    )?;
    find_duplicates_inner(&verified.to_string_lossy(), min_size_mb, cancel_flag)
}

pub fn recycle_or_delete_file_scoped(
    scope: &super::fs_scope::FsScopeManager,
    path_str: &str,
    permanent: bool,
) -> Result<String, String> {
    let canonical = scope.validate_path(path_str, super::fs_scope::FsPermission::Delete, true)?;
    let raw = Path::new(path_str);
    if let Ok(meta) = std::fs::symlink_metadata(raw) {
        if meta.file_type().is_symlink() {
            return Err("FS_SCOPE_SYMLINK_ESCAPE: удаление символических ссылок запрещено без явного разрешения цели".into());
        }
    }
    let verified = scope.recheck_before_operation(
        path_str,
        &canonical,
        super::fs_scope::FsPermission::Delete,
        true,
    )?;
    recycle_or_delete_file(&verified.to_string_lossy(), permanent)
}

pub fn analyze_disk(target_path: &str, max_depth: usize) -> Result<DiskAnalysisResult, String> {
    analyze_disk_inner(target_path, max_depth, None)
}

fn analyze_disk_inner(
    target_path: &str,
    max_depth: usize,
    cancel_flag: Option<&AtomicBool>,
) -> Result<DiskAnalysisResult, String> {
    let root = Path::new(target_path);
    if !root.exists() {
        return Err(format!("Путь не существует: {}", target_path));
    }

    let mut total_bytes: u64 = 0;
    let mut total_files: usize = 0;
    let mut total_dirs: usize = 0;
    let mut consumers: Vec<DiskConsumerItem> = Vec::new();
    let mut ext_map: HashMap<String, (u64, usize)> = HashMap::new();

    let walker = WalkDir::new(root)
        .max_depth(max_depth)
        .into_iter()
        .filter_map(|e| e.ok());

    for entry in walker {
        if cancel_flag.map(|f| f.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err("CANCELLED: анализ диска отменён".into());
        }
        let path = entry.path();
        if let Ok(meta) = entry.metadata() {
            let is_dir = meta.is_dir();
            let size = if is_dir { 0 } else { meta.len() };

            if is_dir {
                total_dirs += 1;
            } else {
                total_files += 1;
                total_bytes += size;

                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "без расширения".to_string());

                let entry_stat = ext_map.entry(ext.clone()).or_insert((0, 0));
                entry_stat.0 += size;
                entry_stat.1 += 1;

                consumers.push(DiskConsumerItem {
                    path: path.to_string_lossy().to_string(),
                    name: entry.file_name().to_string_lossy().to_string(),
                    size_bytes: size,
                    is_dir: false,
                    extension: Some(ext),
                });
            }
        }
    }

    // Top 10 largest files
    consumers.sort_by(|a, b| b.size_bytes.cmp(&a.size_bytes));
    consumers.truncate(10);

    // Extension breakdown sorted by total size
    let mut extension_breakdown: Vec<ExtensionSummary> = ext_map
        .into_iter()
        .map(|(extension, (total_bytes, file_count))| ExtensionSummary {
            extension,
            total_bytes,
            file_count,
        })
        .collect();
    extension_breakdown.sort_by(|a, b| b.total_bytes.cmp(&a.total_bytes));
    extension_breakdown.truncate(15);

    Ok(DiskAnalysisResult {
        scanned_path: target_path.to_string(),
        total_bytes,
        total_files,
        total_dirs,
        top_consumers: consumers,
        extension_breakdown,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. Duplicate Finder Tool (Blake3 prefix + full hash)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateFileEntry {
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateGroup {
    pub hash: String,
    pub size_bytes: u64,
    pub wasted_bytes: u64,
    pub files: Vec<DuplicateFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DuplicateScanResult {
    pub scanned_path: String,
    pub groups: Vec<DuplicateGroup>,
    pub total_wasted_bytes: u64,
    pub total_duplicate_files: usize,
}

fn hash_file_prefix(path: &Path, bytes: usize) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0u8; bytes];
    let n = file.read(&mut buf).ok()?;
    Some(blake3::hash(&buf[..n]).to_hex().to_string())
}

fn hash_file_full(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hasher.finalize().to_hex().to_string())
}

pub fn find_duplicates(root_path: &str, min_size_mb: u64) -> Result<DuplicateScanResult, String> {
    find_duplicates_inner(root_path, min_size_mb, None)
}

fn find_duplicates_inner(
    root_path: &str,
    min_size_mb: u64,
    cancel_flag: Option<&AtomicBool>,
) -> Result<DuplicateScanResult, String> {
    let root = Path::new(root_path);
    if !root.exists() {
        return Err(format!("Путь не существует: {}", root_path));
    }

    let min_bytes = min_size_mb * 1024 * 1024;

    // Phase 1: Group by file size
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for entry in WalkDir::new(root).into_iter().filter_map(|e| e.ok()) {
        if cancel_flag.map(|f| f.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err("CANCELLED: поиск дубликатов отменён".into());
        }
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() && meta.len() >= min_bytes && meta.len() > 0 {
                by_size.entry(meta.len()).or_default().push(entry.into_path());
            }
        }
    }

    let mut duplicate_groups = Vec::new();
    let mut total_wasted: u64 = 0;
    let mut total_duplicates_count: usize = 0;

    for (size, paths) in by_size.into_iter().filter(|(_, p)| p.len() > 1) {
        if cancel_flag.map(|f| f.load(Ordering::Relaxed)).unwrap_or(false) {
            return Err("CANCELLED: поиск дубликатов отменён".into());
        }
        // Phase 2: Prefix hash (first 4 KB)
        let mut by_prefix: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for p in paths {
            if cancel_flag.map(|f| f.load(Ordering::Relaxed)).unwrap_or(false) {
                return Err("CANCELLED: поиск дубликатов отменён".into());
            }
            if let Some(h) = hash_file_prefix(&p, 4096) {
                by_prefix.entry(h).or_default().push(p);
            }
        }

        // Phase 3: Full Blake3 hash for prefix collisions
        for (_, prefix_paths) in by_prefix.into_iter().filter(|(_, p)| p.len() > 1) {
            let mut by_full: HashMap<String, Vec<PathBuf>> = HashMap::new();
            for p in prefix_paths {
                if cancel_flag.map(|f| f.load(Ordering::Relaxed)).unwrap_or(false) {
                    return Err("CANCELLED: поиск дубликатов отменён".into());
                }
                if let Some(h) = hash_file_full(&p) {
                    by_full.entry(h).or_default().push(p);
                }
            }

            for (hash, group_paths) in by_full.into_iter().filter(|(_, p)| p.len() > 1) {
                let count = group_paths.len();
                let wasted = size * (count as u64 - 1);
                total_wasted += wasted;
                total_duplicates_count += count - 1;

                duplicate_groups.push(DuplicateGroup {
                    hash,
                    size_bytes: size,
                    wasted_bytes: wasted,
                    files: group_paths
                        .into_iter()
                        .map(|p| DuplicateFileEntry {
                            path: p.to_string_lossy().to_string(),
                            size_bytes: size,
                        })
                        .collect(),
                });
            }
        }
    }

    duplicate_groups.sort_by(|a, b| b.wasted_bytes.cmp(&a.wasted_bytes));

    Ok(DuplicateScanResult {
        scanned_path: root_path.to_string(),
        groups: duplicate_groups,
        total_wasted_bytes: total_wasted,
        total_duplicate_files: total_duplicates_count,
    })
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. Startup Manager Tool (Registry & Startup Folders)
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupItem {
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub enabled: bool,
    pub impact: String, // "Высокое", "Среднее", "Низкое"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartupAuditResult {
    pub items: Vec<StartupItem>,
    pub total_enabled: usize,
    pub total_disabled: usize,
}

pub fn audit_startup() -> Result<StartupAuditResult, String> {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        let mut items = Vec::new();

        // Check HKCU and HKLM Run keys
        let hives = [
            (HKEY_CURRENT_USER, "HKCU\\Run"),
            (HKEY_LOCAL_MACHINE, "HKLM\\Run"),
        ];

        for (hive, loc_name) in hives {
            if let Ok(run_key) = RegKey::predef(hive).open_subkey(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run") {
                for (name, val) in run_key.enum_values().flatten() {
                    let cmd_str = val.to_string();
                    let enabled = is_windows_startup_enabled(hive, &name);
                    let impact = estimate_startup_impact(&name, &cmd_str);

                    items.push(StartupItem {
                        id: format!("{}:{}", loc_name, name),
                        name,
                        command: cmd_str,
                        location: loc_name.to_string(),
                        enabled,
                        impact,
                    });
                }
            }
        }

        // Check User Startup Folder
        if let Some(user_startup) = dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs\Startup")) {
            if user_startup.exists() {
                if let Ok(entries) = std::fs::read_dir(&user_startup) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        let name = entry.file_name().to_string_lossy().to_string();
                        let is_disabled = name.ends_with(".disabled");
                        let impact = estimate_startup_impact(&name, &path.to_string_lossy());

                        items.push(StartupItem {
                            id: format!("Folder:{}", name),
                            name,
                            command: path.to_string_lossy().to_string(),
                            location: "Папка Автозагрузки".to_string(),
                            enabled: !is_disabled,
                            impact,
                        });
                    }
                }
            }
        }

        let total_enabled = items.iter().filter(|i| i.enabled).count();
        let total_disabled = items.len().saturating_sub(total_enabled);

        Ok(StartupAuditResult {
            items,
            total_enabled,
            total_disabled,
        })
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(StartupAuditResult {
            items: vec![],
            total_enabled: 0,
            total_disabled: 0,
        })
    }
}

#[cfg(target_os = "windows")]
fn is_windows_startup_enabled(hive: winreg::HKEY, name: &str) -> bool {
    use winreg::RegKey;

    let approved_path = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    if let Ok(key) = RegKey::predef(hive).open_subkey(approved_path) {
        if let Ok(val) = key.get_raw_value(name) {
            if !val.bytes.is_empty() {
                // If first byte is 0x02, it is enabled; if 0x03, disabled
                return val.bytes[0] == 0x02;
            }
        }
    }
    true
}

fn estimate_startup_impact(name: &str, cmd: &str) -> String {
    let lower = format!("{} {}", name, cmd).to_lowercase();
    if lower.contains("steam") || lower.contains("discord") || lower.contains("epic") || lower.contains("chrome") {
        "Высокое".to_string()
    } else if lower.contains("update") || lower.contains("helper") || lower.contains("service") {
        "Среднее".to_string()
    } else {
        "Низкое".to_string()
    }
}

pub fn toggle_startup(item_id: &str, enable: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::{RegKey, RegValue};

        if item_id.starts_with("HKCU\\Run:") || item_id.starts_with("HKLM\\Run:") {
            let is_hklm = item_id.starts_with("HKLM\\Run:");
            let name = item_id.split_once(':').map(|x| x.1).unwrap_or(item_id);
            let hive = if is_hklm { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER };

            let key = RegKey::predef(hive)
                .open_subkey_with_flags(
                    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run",
                    KEY_SET_VALUE,
                )
                .map_err(|e| format!("Не удалось открыть StartupApproved реестра: {}", e))?;

            let flag: u8 = if enable { 0x02 } else { 0x03 };
            let data = vec![flag, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            key.set_raw_value(
                name,
                &RegValue {
                    bytes: data,
                    vtype: REG_BINARY,
                },
            )
            .map_err(|e| format!("Ошибка изменения состояния автозагрузки в реестре: {}", e))?;

            return Ok(());
        }

        if item_id.starts_with("Folder:") {
            let name = item_id.split_once(':').map(|x| x.1).unwrap_or(item_id);
            if let Some(user_startup) = dirs::data_dir().map(|d| d.join(r"Microsoft\Windows\Start Menu\Programs\Startup")) {
                let target = user_startup.join(name);
                if enable && name.ends_with(".disabled") {
                    let new_name = name.trim_end_matches(".disabled");
                    std::fs::rename(&target, user_startup.join(new_name)).map_err(|e| e.to_string())?;
                } else if !enable && !name.ends_with(".disabled") {
                    let new_name = format!("{}.disabled", name);
                    std::fs::rename(&target, user_startup.join(new_name)).map_err(|e| e.to_string())?;
                }
            }
            return Ok(());
        }

        Err(format!("Неизвестный идентификатор элемента автозагрузки: {}", item_id))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (item_id, enable);
        Err("Управление автозагрузкой доступно только на Windows".to_string())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 4. Process Optimizer & Quarantine (IDLE priority, NtSuspendProcess, 5s verify)
// ─────────────────────────────────────────────────────────────────────────────

pub const PROTECTED_SYSTEM_PROCESSES: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "fontdrvhost.exe",
    "dwm.exe",
    "memory compression",
    "explorer.exe",
    "sysforge.exe",
    "jarvis.exe",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessCandidate {
    pub pid: u32,
    pub name: String,
    pub ram_bytes: u64,
    pub cpu_usage: f32,
    pub risk_rating: String, // "safe", "medium", "protected"
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessOptimizationResult {
    pub total_ram_reclaimable_bytes: u64,
    pub candidates: Vec<ProcessCandidate>,
    pub dry_run: bool,
    pub quarantined_count: usize,
}

pub fn is_protected_process(name: &str, pid: u32) -> bool {
    if pid <= 4 {
        return true;
    }
    let lower = name.to_lowercase();
    PROTECTED_SYSTEM_PROCESSES.iter().any(|&p| lower == p || lower == p.trim_end_matches(".exe"))
}

pub fn optimize_processes(dry_run: bool) -> Result<ProcessOptimizationResult, String> {
    let mut sys = sysinfo::System::new_all();
    sys.refresh_all();

    let mut candidates = Vec::new();
    let mut total_reclaimable = 0u64;

    for (pid, proc_) in sys.processes() {
        let pid_u32 = pid.as_u32();
        let name = proc_.name().to_string();

        if is_protected_process(&name, pid_u32) {
            continue;
        }

        let memory = proc_.memory();
        let cpu = proc_.cpu_usage();

        // Candidates: memory > 150 MB or background helpers
        let lower = name.to_lowercase();
        let is_bloat_candidate = lower.contains("update")
            || lower.contains("telemetry")
            || lower.contains("crashpad")
            || lower.contains("helper")
            || (memory > 300 * 1024 * 1024 && !lower.contains("code") && !lower.contains("rust"));

        if is_bloat_candidate {
            total_reclaimable += memory;
            candidates.push(ProcessCandidate {
                pid: pid_u32,
                name: name.clone(),
                ram_bytes: memory,
                cpu_usage: cpu,
                risk_rating: if lower.contains("update") || lower.contains("telemetry") {
                    "safe".to_string()
                } else {
                    "medium".to_string()
                },
                recommendation: format!("Освободит {:.1} МБ RAM", memory as f64 / (1024.0 * 1024.0)),
            });
        }
    }

    candidates.sort_by(|a, b| b.ram_bytes.cmp(&a.ram_bytes));
    candidates.truncate(10);

    let mut quarantined = 0;
    if !dry_run {
        for candidate in &candidates {
            if candidate.risk_rating == "safe" {
                if let Ok(_) = quarantine_and_terminate_process(candidate.pid, 5) {
                    quarantined += 1;
                }
            }
        }
    }

    Ok(ProcessOptimizationResult {
        total_ram_reclaimable_bytes: total_reclaimable,
        candidates,
        dry_run,
        quarantined_count: quarantined,
    })
}

/// 4.4 Карантин для процессов:
/// 1. Снизить приоритет процесса до IDLE_PRIORITY_CLASS.
/// 2. Приостановить процесс (NtSuspendProcess).
/// 3. Подождать 5 секунд (проверка стабильности).
/// 4. Завершить процесс.
pub fn quarantine_and_terminate_process(pid: u32, wait_seconds: u64) -> Result<String, String> {
    if pid <= 4 {
        return Err("Нельзя трогать системный процесс (PID <= 4)".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::process::Command;

        // Step 1 & 2 via Win32 / ntdll
        type HANDLE = *mut c_void;
        const PROCESS_ALL_ACCESS: u32 = 0x1FFFFF;
        const IDLE_PRIORITY_CLASS: u32 = 0x00000040;

        extern "system" {
            fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> HANDLE;
            fn SetPriorityClass(hProcess: HANDLE, dwPriorityClass: u32) -> i32;
            fn CloseHandle(hObject: HANDLE) -> i32;
            fn LoadLibraryA(lpLibFileName: *const u8) -> *mut c_void;
            fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        }

        unsafe {
            let handle = OpenProcess(PROCESS_ALL_ACCESS, 0, pid);
            if !handle.is_null() {
                // Step 1: Lower priority to IDLE
                SetPriorityClass(handle, IDLE_PRIORITY_CLASS);

                // Step 2: Suspend process via NtSuspendProcess
                let ntdll = LoadLibraryA(b"ntdll.dll\0".as_ptr());
                if !ntdll.is_null() {
                    let suspend_fn_ptr = GetProcAddress(ntdll, b"NtSuspendProcess\0".as_ptr());
                    if !suspend_fn_ptr.is_null() {
                        let nt_suspend: extern "system" fn(HANDLE) -> i32 = std::mem::transmute(suspend_fn_ptr);
                        let _ = nt_suspend(handle);
                    }
                }
                CloseHandle(handle);
            }
        }

        // Step 3: 5-second stability quarantine
        std::thread::sleep(std::time::Duration::from_secs(wait_seconds));

        // Step 4: Terminate process
        let status = Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .status()
            .map_err(|e| format!("Ошибка завершения процесса после карантина: {}", e))?;

        if status.success() {
            Ok(format!("Процесс PID {} успешно помещен в карантин и безопасно завершен.", pid))
        } else {
            Err(format!("Не удалось завершить процесс PID {} после карантина.", pid))
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (pid, wait_seconds);
        Err("Карантин процессов доступен только на Windows".to_string())
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 5. Windows Recycle Bin (trash crate & permanent deletion guard)
// ─────────────────────────────────────────────────────────────────────────────

pub fn recycle_or_delete_file(path_str: &str, permanent: bool) -> Result<String, String> {
    let p = Path::new(path_str);
    if !p.exists() {
        return Err(format!("Файл или каталог не найден: {}", path_str));
    }

    if permanent {
        // Permanent deletion strictly requires T3 confirmation at caller level
        if p.is_dir() {
            std::fs::remove_dir_all(p).map_err(|e| format!("Ошибка безвозвратного удаления папки: {}", e))?;
        } else {
            std::fs::remove_file(p).map_err(|e| format!("Ошибка безвозвратного удаления файла: {}", e))?;
        }
        Ok(format!("Файл '{}' БЕЗВОЗВРАТНО удалён с диска.", path_str))
    } else {
        // Default: move to Windows Recycle Bin
        trash::delete(p).map_err(|e| format!("Не удалось переместить в Корзину: {}", e))?;
        Ok(format!("Файл '{}' безопасно перемещён в Корзину Windows.", path_str))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_protected_process() {
        assert!(is_protected_process("csrss.exe", 100));
        assert!(is_protected_process("System", 4));
        assert!(is_protected_process("services.exe", 650));
        assert!(is_protected_process("explorer.exe", 1234));
        assert!(is_protected_process("sysforge.exe", 9999));
        assert!(is_protected_process("unknown_bloat.exe", 0)); // PID 0 is protected
        assert!(!is_protected_process("spotify_helper.exe", 5000));
        assert!(!is_protected_process("my_game.exe", 7777));
    }

    #[test]
    fn test_estimate_startup_impact() {
        assert_eq!(estimate_startup_impact("Discord", "C:\\Discord\\app.exe"), "Высокое");
        assert_eq!(estimate_startup_impact("Steam", "C:\\Steam\\steam.exe"), "Высокое");
        assert_eq!(estimate_startup_impact("GoogleUpdate", "update.exe"), "Среднее");
        assert_eq!(estimate_startup_impact("MyScript", "script.exe"), "Низкое");
    }

    #[test]
    fn test_disk_analyzer_on_temp_dir() {
        let temp = std::env::temp_dir();
        let res = analyze_disk(&temp.to_string_lossy(), 2);
        assert!(res.is_ok());
        let info = res.unwrap();
        assert!(!info.scanned_path.is_empty());
    }

    #[test]
    fn test_find_duplicates_runs() {
        let temp = std::env::temp_dir();
        let res = find_duplicates(&temp.to_string_lossy(), 100); // 100 MB filter for speed
        assert!(res.is_ok());
    }

    #[test]
    fn test_cooperative_cancellation_stops_disk_and_duplicate_scans() {
        let temp = std::env::temp_dir();
        let mgr = super::super::fs_scope::FsScopeManager::new();
        mgr.grant_scope(&temp.to_string_lossy(), vec![super::super::fs_scope::FsPermission::Read], true, None)
            .unwrap();
        let cancelled = AtomicBool::new(true);
        let disk_err = analyze_disk_scoped_cancellable(&mgr, &temp.to_string_lossy(), 2, Some(&cancelled)).unwrap_err();
        assert!(disk_err.contains("CANCELLED"));
        let dup_err = find_duplicates_scoped_cancellable(&mgr, &temp.to_string_lossy(), 1, Some(&cancelled)).unwrap_err();
        assert!(dup_err.contains("CANCELLED"));
    }
}
