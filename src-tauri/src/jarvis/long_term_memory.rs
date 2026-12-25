use crate::jarvis::brain::redaction::Redactor;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::Manager;
use uuid::Uuid;

const VERSION: u32 = 1;
const MAX_RECORDS: usize = 1000;
const MAX_CONTENT: usize = 4000;
const DEFAULT_PROFILE: &str = "default";
static STORE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    UserPreferences,
    UserFacts,
    Projects,
    TechnicalKnowledge,
    Workflows,
    ConversationSummaries,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MemoryAccess {
    CloudAllowed,
    LocalOnly,
}

impl Default for MemoryAccess {
    fn default() -> Self {
        Self::LocalOnly
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryRecord {
    pub id: String,
    pub category: Category,
    pub content: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub source: String,
    pub confidence: f32,
    pub tags: Vec<String>,
    pub version: u32,
    #[serde(default)]
    pub access: MemoryAccess,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default = "default_profile_string")]
    pub profile_id: String,
}

fn default_profile_string() -> String {
    DEFAULT_PROFILE.to_string()
}

#[derive(Serialize, Deserialize)]
struct Archive {
    version: u32,
    records: Vec<MemoryRecord>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MemoryInput {
    pub category: Category,
    pub content: String,
    pub tags: Vec<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub confidence: Option<f32>,
    #[serde(default)]
    pub access: Option<MemoryAccess>,
    #[serde(default)]
    pub expires_at: Option<u64>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn normalize_profile_id(profile_id: Option<String>) -> Result<String, String> {
    let raw = profile_id.unwrap_or_else(|| DEFAULT_PROFILE.to_string());
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 64
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("Некорректный идентификатор профиля памяти".into());
    }
    Ok(trimmed.to_lowercase())
}

fn profile_path(base_dir: &Path, profile_id: &str) -> PathBuf {
    if profile_id == DEFAULT_PROFILE {
        base_dir.join("jarvis-memory-v1.json")
    } else {
        base_dir.join(format!("jarvis-memory-v1-{profile_id}.json"))
    }
}

fn app_memory_path(app: &tauri::AppHandle, profile_id: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(profile_path(&dir, profile_id))
}

fn contains_secret(content: &str) -> bool {
    let redacted = Redactor::sanitize(content);
    redacted.contains("[REDACTED_PRIVATE_KEY]")
        || redacted.contains("[REDACTED_OPENAI_KEY]")
        || redacted.contains("[REDACTED_ANTHROPIC_KEY]")
        || redacted.contains("[REDACTED_GOOGLE_KEY]")
        || redacted.contains("[REDACTED_GITHUB_TOKEN]")
        || redacted.contains("[REDACTED_PASSWORD]")
        || redacted.contains("Bearer [REDACTED_TOKEN]")
}

fn validate_input(content: &str, tags: &[String]) -> Result<(), String> {
    if content.trim().is_empty() || content.chars().count() > MAX_CONTENT {
        return Err("Запись должна содержать от 1 до 4000 символов".into());
    }
    if tags.len() > 12 || tags.iter().any(|t| t.trim().is_empty() || t.chars().count() > 64) {
        return Err("Допускается до 12 непустых тегов длиной до 64 символов".into());
    }
    if contains_secret(content) {
        return Err("Запись содержит возможный секрет (ключ/пароль/токен) и не сохраняется в память".into());
    }
    Ok(())
}

fn validate_archive(archive: &Archive) -> Result<(), String> {
    if archive.version != VERSION || archive.records.len() > MAX_RECORDS {
        return Err("Неподдерживаемая версия или размер архива".into());
    }
    let mut ids = HashSet::new();
    for r in &archive.records {
        validate_input(&r.content, &r.tags)?;
        if Uuid::parse_str(&r.id).is_err()
            || !ids.insert(&r.id)
            || r.version != VERSION
            || !r.confidence.is_finite()
            || !(0.0..=1.0).contains(&r.confidence)
        {
            return Err("Некорректная запись памяти".into());
        }
    }
    Ok(())
}

fn load(path: &Path) -> Result<Archive, String> {
    if !path.exists() {
        return Ok(Archive {
            version: VERSION,
            records: vec![],
        });
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let archive: Archive =
        serde_json::from_slice(&bytes).map_err(|e| format!("Не удалось прочитать память: {e}"))?;
    validate_archive(&archive)?;
    Ok(archive)
}

fn save(path: &Path, archive: &Archive) -> Result<(), String> {
    validate_archive(archive)?;
    fs::create_dir_all(path.parent().ok_or("Нет каталога памяти")?)
        .map_err(|e| e.to_string())?;
    let temp = path.with_extension("tmp");
    let data = serde_json::to_vec_pretty(archive).map_err(|e| e.to_string())?;
    fs::write(&temp, data).map_err(|e| e.to_string())?;
    fs::rename(&temp, path).map_err(|e| e.to_string())
}

fn is_expired(record: &MemoryRecord, now_ts: u64) -> bool {
    record.expires_at.map(|exp| exp <= now_ts).unwrap_or(false)
}

fn rank(
    records: Vec<MemoryRecord>,
    query: &str,
    limit: usize,
    cloud_only_safe: bool,
    category_filter: Option<&Category>,
    now_ts: u64,
) -> Vec<MemoryRecord> {
    let terms: Vec<String> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| s.chars().count() >= 3)
        .map(str::to_owned)
        .collect();

    let mut scored: Vec<_> = records
        .into_iter()
        .filter(|r| !is_expired(r, now_ts))
        .filter(|r| !cloud_only_safe || r.access == MemoryAccess::CloudAllowed)
        .filter(|r| category_filter.map(|c| &r.category == c).unwrap_or(true))
        .filter_map(|r| {
            let text = format!("{} {}", r.content, r.tags.join(" ")).to_lowercase();
            let term_hits = terms.iter().filter(|t| text.contains(t.as_str())).count();
            if !terms.is_empty() && term_hits == 0 {
                None
            } else {
                // Boost explicit user records and higher confidence slightly when term hits tie.
                let source_bonus = if r.source == "user" { 10 } else { 0 };
                let conf_bonus = (r.confidence * 5.0) as usize;
                let total_score = term_hits * 100 + source_bonus + conf_bonus;
                Some((total_score, r))
            }
        })
        .collect();

    scored.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.updated_at.cmp(&a.1.updated_at)));
    scored
        .into_iter()
        .take(limit.min(100))
        .map(|(_, r)| r)
        .collect()
}

fn remember_at(path: &Path, profile_id: &str, input: MemoryInput) -> Result<MemoryRecord, String> {
    let trimmed = input.content.trim().to_string();
    let tags: Vec<String> = input.tags.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    validate_input(&trimmed, &tags)?;

    let mut archive = load(path)?;
    if let Some(existing) = archive
        .records
        .iter()
        .find(|r| r.category == input.category && r.content == trimmed)
    {
        return Ok(existing.clone());
    }
    if archive.records.len() >= MAX_RECORDS {
        return Err("Достигнут лимит записей памяти (1000)".into());
    }

    let ts = now();
    let confidence = input.confidence.unwrap_or(1.0);
    if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
        return Err("Некорректное значение confidence (ожидается 0..1)".into());
    }

    let record = MemoryRecord {
        id: Uuid::new_v4().to_string(),
        category: input.category,
        content: trimmed,
        created_at: ts,
        updated_at: ts,
        source: input.source.unwrap_or_else(|| "user".into()),
        confidence,
        tags,
        version: VERSION,
        access: input.access.unwrap_or(MemoryAccess::LocalOnly),
        expires_at: input.expires_at,
        profile_id: profile_id.to_string(),
    };
    archive.records.push(record.clone());
    save(path, &archive)?;
    Ok(record)
}

fn update_at(path: &Path, id: &str, input: MemoryInput) -> Result<MemoryRecord, String> {
    let trimmed = input.content.trim().to_string();
    let tags: Vec<String> = input.tags.into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    validate_input(&trimmed, &tags)?;

    let mut archive = load(path)?;
    if archive
        .records
        .iter()
        .any(|r| r.id != id && r.category == input.category && r.content == trimmed)
    {
        return Err("Такая запись уже существует".into());
    }
    let record = archive
        .records
        .iter_mut()
        .find(|r| r.id == id)
        .ok_or("Запись не найдена")?;
    record.category = input.category;
    record.content = trimmed;
    record.tags = tags;
    record.updated_at = now();
    if let Some(src) = input.source {
        record.source = src;
    } else {
        record.source = "user".into();
    }
    if let Some(conf) = input.confidence {
        if !conf.is_finite() || !(0.0..=1.0).contains(&conf) {
            return Err("Некорректное значение confidence (ожидается 0..1)".into());
        }
        record.confidence = conf;
    }
    if let Some(access) = input.access {
        record.access = access;
    }
    record.expires_at = input.expires_at;
    let result = record.clone();
    save(path, &archive)?;
    Ok(result)
}

fn forget_at(path: &Path, id: &str) -> Result<(), String> {
    let mut archive = load(path)?;
    let before = archive.records.len();
    archive.records.retain(|r| r.id != id);
    if before == archive.records.len() {
        return Err("Запись не найдена".into());
    }
    save(path, &archive)
}

fn import_json_at(path: &Path, profile_id: &str, json: &str) -> Result<usize, String> {
    if json.len() > 8_000_000 {
        return Err("Архив слишком большой".into());
    }
    let imported: Archive = serde_json::from_str(json).map_err(|e| format!("Некорректный JSON импорта: {e}"))?;
    validate_archive(&imported)?;
    let mut archive = load(path)?;
    let mut count = 0;
    for mut record in imported.records {
        record.profile_id = profile_id.to_string();
        if !archive
            .records
            .iter()
            .any(|r| r.id == record.id || (r.category == record.category && r.content == record.content))
        {
            if archive.records.len() >= MAX_RECORDS {
                return Err("Превышен лимит записей памяти при импорте".into());
            }
            archive.records.push(record);
            count += 1;
        }
    }
    save(path, &archive)?;
    Ok(count)
}

#[tauri::command]
pub fn memory_remember(
    app: tauri::AppHandle,
    input: MemoryInput,
    profile_id: Option<String>,
) -> Result<MemoryRecord, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    remember_at(&path, &profile, input)
}

#[tauri::command]
pub fn memory_search(
    app: tauri::AppHandle,
    query: String,
    limit: Option<usize>,
    cloud_only_safe: Option<bool>,
    category: Option<Category>,
    profile_id: Option<String>,
) -> Result<Vec<MemoryRecord>, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    Ok(rank(
        load(&path)?.records,
        &query,
        limit.unwrap_or(20),
        cloud_only_safe.unwrap_or(false),
        category.as_ref(),
        now(),
    ))
}

#[tauri::command]
pub fn memory_list(
    app: tauri::AppHandle,
    category: Option<Category>,
    limit: Option<usize>,
    profile_id: Option<String>,
) -> Result<Vec<MemoryRecord>, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    Ok(rank(
        load(&path)?.records,
        "",
        limit.unwrap_or(100),
        false,
        category.as_ref(),
        now(),
    ))
}

#[tauri::command]
pub fn memory_read(
    app: tauri::AppHandle,
    id: String,
    profile_id: Option<String>,
) -> Result<Option<MemoryRecord>, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    Ok(load(&path)?.records.into_iter().find(|r| r.id == id))
}

#[tauri::command]
pub fn memory_update(
    app: tauri::AppHandle,
    id: String,
    input: MemoryInput,
    profile_id: Option<String>,
) -> Result<MemoryRecord, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    update_at(&path, &id, input)
}

#[tauri::command]
pub fn memory_forget(
    app: tauri::AppHandle,
    id: String,
    profile_id: Option<String>,
) -> Result<(), String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    forget_at(&path, &id)
}

#[tauri::command]
pub fn memory_export(
    app: tauri::AppHandle,
    format: String,
    profile_id: Option<String>,
) -> Result<String, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let archive = load(&app_memory_path(&app, &profile)?)?;
    match format.as_str() {
        "json" => serde_json::to_string_pretty(&archive).map_err(|e| e.to_string()),
        "markdown" => Ok(archive
            .records
            .iter()
            .map(|r| {
                format!(
                    "## {:?}\n\n{}\n\nТеги: {}\nДоступ: {:?}",
                    r.category,
                    r.content,
                    r.tags.join(", "),
                    r.access
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n")),
        _ => Err("Неизвестный формат".into()),
    }
}

#[tauri::command]
pub fn memory_import(
    app: tauri::AppHandle,
    json: String,
    profile_id: Option<String>,
) -> Result<usize, String> {
    let profile = normalize_profile_id(profile_id)?;
    let _lock = STORE_LOCK.lock().map_err(|e| e.to_string())?;
    let path = app_memory_path(&app, &profile)?;
    import_json_at(&path, &profile, &json)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_mem_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("jarvis_mem_test_{}_{}", name, Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn validates_and_ranks_and_blocks_secrets() {
        assert!(validate_input(" ", &[]).is_err());
        assert!(validate_input("Рабочий проект", &[]).is_ok());
        assert!(validate_input("Мой ключ sk-abcdef12345678901234567890", &[]).is_err());

        let r1 = MemoryRecord {
            id: Uuid::new_v4().to_string(),
            category: Category::Projects,
            content: "Проект альфа на Rust".into(),
            created_at: 1,
            updated_at: 1,
            source: "user".into(),
            confidence: 1.0,
            tags: vec!["rust".into()],
            version: VERSION,
            access: MemoryAccess::CloudAllowed,
            expires_at: None,
            profile_id: "default".into(),
        };
        let r2 = MemoryRecord {
            id: Uuid::new_v4().to_string(),
            category: Category::UserFacts,
            content: "Локальная заметка альфа".into(),
            created_at: 2,
            updated_at: 2,
            source: "user".into(),
            confidence: 1.0,
            tags: vec![],
            version: VERSION,
            access: MemoryAccess::LocalOnly,
            expires_at: None,
            profile_id: "default".into(),
        };
        let r3 = MemoryRecord {
            expires_at: Some(10),
            ..r1.clone()
        };

        assert_eq!(rank(vec![r1.clone(), r2.clone()], "альфа", 10, false, None, 100).len(), 2);
        assert_eq!(rank(vec![r1.clone(), r2], "альфа", 10, true, None, 100).len(), 1);
        assert!(rank(vec![r3], "альфа", 10, false, None, 100).is_empty());
        assert!(rank(vec![r1], "бета", 1, false, None, 100).is_empty());
    }

    #[test]
    fn persistence_update_delete_import_and_profile_isolation() {
        let dir = temp_mem_dir("crud");
        let alice_path = profile_path(&dir, "alice");
        let bob_path = profile_path(&dir, "bob");

        let rec = remember_at(
            &alice_path,
            "alice",
            MemoryInput {
                category: Category::Projects,
                content: "Jarvis 2.0 разработка".into(),
                tags: vec!["jarvis".into()],
                source: None,
                confidence: Some(0.9),
                access: Some(MemoryAccess::LocalOnly),
                expires_at: None,
            },
        )
        .unwrap();

        // Bob's profile must remain isolated
        assert!(load(&bob_path).unwrap().records.is_empty());

        // Duplicate remember returns existing ID
        let dup = remember_at(
            &alice_path,
            "alice",
            MemoryInput {
                category: Category::Projects,
                content: "Jarvis 2.0 разработка".into(),
                tags: vec!["jarvis".into()],
                source: None,
                confidence: Some(0.9),
                access: Some(MemoryAccess::LocalOnly),
                expires_at: None,
            },
        )
        .unwrap();
        assert_eq!(dup.id, rec.id);

        // Update keeps same ID without creating duplicates
        let updated = update_at(
            &alice_path,
            &rec.id,
            MemoryInput {
                category: Category::Projects,
                content: "Jarvis 2.0 релиз".into(),
                tags: vec!["jarvis".into(), "release".into()],
                source: None,
                confidence: Some(1.0),
                access: Some(MemoryAccess::CloudAllowed),
                expires_at: None,
            },
        )
        .unwrap();
        assert_eq!(updated.id, rec.id);
        assert_eq!(load(&alice_path).unwrap().records.len(), 1);

        // Delete removes permanently
        forget_at(&alice_path, &rec.id).unwrap();
        assert!(load(&alice_path).unwrap().records.is_empty());

        // Invalid import rejected
        assert!(import_json_at(&alice_path, "alice", "{invalid").is_err());

        // Valid archive imported into Bob's profile
        let archive = serde_json::to_string(&Archive {
            version: VERSION,
            records: vec![updated],
        })
        .unwrap();
        assert_eq!(import_json_at(&bob_path, "bob", &archive).unwrap(), 1);
        assert_eq!(load(&bob_path).unwrap().records[0].profile_id, "bob");

        // Corrupted file rejected honestly
        fs::write(&alice_path, "not json").unwrap();
        assert!(load(&alice_path).is_err());

        let _ = fs::remove_dir_all(&dir);
    }
}
