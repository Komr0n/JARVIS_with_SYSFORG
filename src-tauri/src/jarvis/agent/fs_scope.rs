use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsPermission {
    Read,
    Write,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsScopeGrant {
    pub id: String,
    pub path: String,
    pub permissions: Vec<FsPermission>,
    pub recursive: bool,
    pub label: String,
    pub granted_at: u64,
}

#[derive(Clone, Default)]
pub struct FsScopeManager {
    grants: Arc<Mutex<HashMap<String, (FsScopeGrant, PathBuf)>>>,
}

const RESERVED_WIN_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL",
    "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
    "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn check_forbidden_raw_path(raw: &str) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("FS_SCOPE_INVALID_PATH: путь пуст".into());
    }
    if trimmed.contains('\0') {
        return Err("FS_SCOPE_INVALID_PATH: путь содержит недопустимый символ NUL".into());
    }

    let lower = trimmed.to_lowercase();
    if lower.starts_with(r"\\.\") || lower.starts_with(r"\\?\pipe\") || lower.starts_with("/dev/") {
        return Err("FS_SCOPE_FORBIDDEN_SPECIAL: доступ к специальным устройствам запрещён".into());
    }

    let p = Path::new(trimmed);
    for comp in p.components() {
        match comp {
            Component::ParentDir => {
                return Err("FS_SCOPE_TRAVERSAL: обнаружен path traversal ('..')".into());
            }
            Component::Normal(name) => {
                let s = name.to_string_lossy();
                let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
                if RESERVED_WIN_NAMES.contains(&stem.as_str()) {
                    return Err(format!(
                        "FS_SCOPE_FORBIDDEN_SPECIAL: зарезервированное системное имя '{}'",
                        stem
                    ));
                }
            }
            _ => {}
        }
    }

    Ok(())
}

/// Canonicalize an existing path, or for a non-existent target (e.g., write),
/// canonicalize its nearest existing ancestor and append the remaining normal components.
fn canonicalize_strict(path: &Path, must_exist: bool) -> Result<PathBuf, String> {
    if path.exists() || path.symlink_metadata().is_ok() {
        return std::fs::canonicalize(path)
            .map_err(|e| format!("FS_SCOPE_RESOLVE_ERROR: не удалось разрешить путь: {}", e));
    }
    if must_exist {
        return Err(format!("FS_SCOPE_NOT_FOUND: путь не существует: {}", path.display()));
    }

    let mut missing = Vec::new();
    let mut cursor = path;
    while !cursor.exists() {
        let name = cursor
            .file_name()
            .ok_or_else(|| "FS_SCOPE_RESOLVE_ERROR: не удалось определить родительский каталог".to_string())?;
        missing.push(name.to_os_string());
        cursor = cursor
            .parent()
            .ok_or_else(|| "FS_SCOPE_RESOLVE_ERROR: нет существующего родительского каталога".to_string())?;
    }

    let mut resolved = std::fs::canonicalize(cursor)
        .map_err(|e| format!("FS_SCOPE_RESOLVE_ERROR: {}", e))?;
    for part in missing.into_iter().rev() {
        resolved.push(part);
    }
    Ok(resolved)
}

fn is_within_root(target: &Path, root: &Path, recursive: bool) -> bool {
    if !target.starts_with(root) {
        return false;
    }
    if recursive || target == root {
        return true;
    }
    target.parent() == Some(root)
}

fn reject_symlink_escape(raw_path: &Path, canonical_path: &Path, grant_root: &Path, recursive: bool) -> Result<(), String> {
    if let Ok(meta) = std::fs::symlink_metadata(raw_path) {
        if meta.file_type().is_symlink() && !is_within_root(canonical_path, grant_root, recursive) {
            return Err("FS_SCOPE_SYMLINK_ESCAPE: ссылка ведёт за пределы разрешённой области".into());
        }
    }
    Ok(())
}

impl FsScopeManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn grant_scope(
        &self,
        raw_path: &str,
        permissions: Vec<FsPermission>,
        recursive: bool,
        label: Option<String>,
    ) -> Result<FsScopeGrant, String> {
        check_forbidden_raw_path(raw_path)?;
        if permissions.is_empty() {
            return Err("FS_SCOPE_EMPTY_PERMS: необходимо указать хотя бы одно право".into());
        }

        let canonical = canonicalize_strict(Path::new(raw_path.trim()), true)?;
        let mut deduped = Vec::new();
        for p in permissions {
            if !deduped.contains(&p) {
                deduped.push(p);
            }
        }

        let grant = FsScopeGrant {
            id: Uuid::new_v4().to_string(),
            path: canonical.to_string_lossy().to_string(),
            permissions: deduped,
            recursive,
            label: label.unwrap_or_else(|| canonical.to_string_lossy().to_string()),
            granted_at: now_secs(),
        };

        let mut map = self.grants.lock().map_err(|_| "FS_SCOPE_LOCK_ERROR".to_string())?;
        map.insert(grant.id.clone(), (grant.clone(), canonical));
        Ok(grant)
    }

    pub fn revoke_scope(&self, scope_id: &str) -> Result<bool, String> {
        let mut map = self.grants.lock().map_err(|_| "FS_SCOPE_LOCK_ERROR".to_string())?;
        Ok(map.remove(scope_id).is_some())
    }

    pub fn list_scopes(&self) -> Result<Vec<FsScopeGrant>, String> {
        let map = self.grants.lock().map_err(|_| "FS_SCOPE_LOCK_ERROR".to_string())?;
        Ok(map.values().map(|(g, _)| g.clone()).collect())
    }

    pub fn clear_all(&self) -> Result<(), String> {
        let mut map = self.grants.lock().map_err(|_| "FS_SCOPE_LOCK_ERROR".to_string())?;
        map.clear();
        Ok(())
    }

    /// Validate that `raw_path` lies inside an active scope that grants `required`.
    /// Rejects traversal, special device files, symlinks escaping scope, and missing scopes.
    pub fn validate_path(
        &self,
        raw_path: &str,
        required: FsPermission,
        must_exist: bool,
    ) -> Result<PathBuf, String> {
        check_forbidden_raw_path(raw_path)?;
        let raw = Path::new(raw_path.trim());
        let canonical = canonicalize_strict(raw, must_exist)?;

        let map = self.grants.lock().map_err(|_| "FS_SCOPE_LOCK_ERROR".to_string())?;
        if map.is_empty() {
            return Err(format!(
                "FS_SCOPE_DENIED: нет разрешённых областей файловой системы для операции {:?}",
                required
            ));
        }

        let is_symlink = std::fs::symlink_metadata(raw)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);

        let mut matched_path_without_perm = false;
        let mut saw_symlink_escape = false;

        for (grant, root) in map.values() {
            if is_within_root(&canonical, root, grant.recursive) {
                if grant.permissions.contains(&required) {
                    reject_symlink_escape(raw, &canonical, root, grant.recursive)?;
                    return Ok(canonical);
                } else {
                    matched_path_without_perm = true;
                }
            } else if is_symlink {
                saw_symlink_escape = true;
            }
        }

        if matched_path_without_perm {
            return Err(format!(
                "FS_SCOPE_PERM_DENIED: путь разрешён, но право {:?} не выдано",
                required
            ));
        }
        if saw_symlink_escape {
            return Err("FS_SCOPE_SYMLINK_ESCAPE: ссылка ведёт за пределы разрешённой области".into());
        }

        Err(format!(
            "FS_SCOPE_DENIED: путь '{}' находится вне разрешённых областей",
            raw_path
        ))
    }

    /// Re-verify immediately prior to side effect to reduce TOCTOU exposure.
    pub fn recheck_before_operation(
        &self,
        raw_path: &str,
        expected_canonical: &Path,
        required: FsPermission,
        must_exist: bool,
    ) -> Result<PathBuf, String> {
        let current = self.validate_path(raw_path, required, must_exist)?;
        if current != expected_canonical {
            return Err("FS_SCOPE_TOCTOU: путь изменился между проверкой и выполнением операции".into());
        }
        Ok(current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jarvis_fs_scope_{}_{}", name, Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_allowed_and_outside_scope() {
        let allowed = make_temp_dir("allowed");
        let outside = make_temp_dir("outside");
        let file_in = allowed.join("note.txt");
        let file_out = outside.join("secret.txt");
        fs::write(&file_in, "ok").unwrap();
        fs::write(&file_out, "secret").unwrap();

        let mgr = FsScopeManager::new();
        mgr.grant_scope(&allowed.to_string_lossy(), vec![FsPermission::Read], true, None)
            .unwrap();

        assert!(mgr.validate_path(&file_in.to_string_lossy(), FsPermission::Read, true).is_ok());
        assert!(mgr.validate_path(&file_out.to_string_lossy(), FsPermission::Read, true).is_err());

        // Sibling directory sharing the same string prefix must NOT pass component-based starts_with.
        let sibling_prefix = PathBuf::from(format!("{}_sibling", allowed.to_string_lossy()));
        fs::create_dir_all(&sibling_prefix).unwrap();
        let sibling_file = sibling_prefix.join("leak.txt");
        fs::write(&sibling_file, "secret").unwrap();
        assert!(mgr.validate_path(&sibling_file.to_string_lossy(), FsPermission::Read, true).is_err());

        let _ = fs::remove_dir_all(&allowed);
        let _ = fs::remove_dir_all(&outside);
        let _ = fs::remove_dir_all(&sibling_prefix);
    }

    #[test]
    fn test_traversal_and_special_paths_rejected() {
        let allowed = make_temp_dir("traversal");
        let mgr = FsScopeManager::new();
        mgr.grant_scope(&allowed.to_string_lossy(), vec![FsPermission::Read], true, None)
            .unwrap();

        let traversal = format!("{}\\..\\outside.txt", allowed.to_string_lossy());
        assert!(mgr.validate_path(&traversal, FsPermission::Read, false).unwrap_err().contains("TRAVERSAL"));
        assert!(mgr.validate_path(r"\\.\PhysicalDrive0", FsPermission::Read, false).unwrap_err().contains("FORBIDDEN_SPECIAL"));
        assert!(mgr.validate_path(&format!("{}\\CON.txt", allowed.to_string_lossy()), FsPermission::Write, false)
            .unwrap_err()
            .contains("FORBIDDEN_SPECIAL"));

        let _ = fs::remove_dir_all(&allowed);
    }

    #[test]
    fn test_separate_read_write_delete_permissions() {
        let allowed = make_temp_dir("perms");
        let file_in = allowed.join("data.txt");
        fs::write(&file_in, "ok").unwrap();

        let mgr = FsScopeManager::new();
        mgr.grant_scope(&allowed.to_string_lossy(), vec![FsPermission::Read], true, None)
            .unwrap();

        assert!(mgr.validate_path(&file_in.to_string_lossy(), FsPermission::Read, true).is_ok());
        assert!(mgr.validate_path(&file_in.to_string_lossy(), FsPermission::Write, true)
            .unwrap_err()
            .contains("PERM_DENIED"));
        assert!(mgr.validate_path(&file_in.to_string_lossy(), FsPermission::Delete, true)
            .unwrap_err()
            .contains("PERM_DENIED"));

        let _ = fs::remove_dir_all(&allowed);
    }

    #[test]
    fn test_revoke_and_toctou_detection() {
        let allowed = make_temp_dir("revoke");
        let file_in = allowed.join("doc.txt");
        let other = allowed.join("other.txt");
        fs::write(&file_in, "ok").unwrap();
        fs::write(&other, "other").unwrap();

        let mgr = FsScopeManager::new();
        let grant = mgr
            .grant_scope(&allowed.to_string_lossy(), vec![FsPermission::Read], true, None)
            .unwrap();

        let resolved = mgr.validate_path(&file_in.to_string_lossy(), FsPermission::Read, true).unwrap();
        // TOCTOU mismatch
        assert!(mgr
            .recheck_before_operation(&other.to_string_lossy(), &resolved, FsPermission::Read, true)
            .unwrap_err()
            .contains("TOCTOU"));

        // Revoke scope
        assert!(mgr.revoke_scope(&grant.id).unwrap());
        assert!(mgr.validate_path(&file_in.to_string_lossy(), FsPermission::Read, true).is_err());

        let _ = fs::remove_dir_all(&allowed);
    }

    #[test]
    fn test_symlink_escape_rejected() {
        let allowed = make_temp_dir("sym_in");
        let outside = make_temp_dir("sym_out");
        let target = outside.join("outside.txt");
        fs::write(&target, "secret").unwrap();
        let link = allowed.join("escape.txt");

        #[cfg(target_os = "windows")]
        let link_res = std::os::windows::fs::symlink_file(&target, &link);
        #[cfg(not(target_os = "windows"))]
        let link_res = std::os::unix::fs::symlink(&target, &link);

        // Windows may require Developer Mode/admin for file symlinks; test directory junction or skip gracefully only if OS refuses creation.
        if link_res.is_ok() {
            let mgr = FsScopeManager::new();
            mgr.grant_scope(&allowed.to_string_lossy(), vec![FsPermission::Read], true, None)
                .unwrap();
            let err = mgr.validate_path(&link.to_string_lossy(), FsPermission::Read, true).unwrap_err();
            assert!(err.contains("SYMLINK_ESCAPE") || err.contains("FS_SCOPE_DENIED"));
        }

        let _ = fs::remove_dir_all(&allowed);
        let _ = fs::remove_dir_all(&outside);
    }
}
