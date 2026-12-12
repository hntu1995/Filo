use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use uuid::Uuid;

use crate::models::{ActivityEntry, AppConfig};

pub struct Storage {
    base_dir: PathBuf,
    conn: Mutex<Connection>,
}

impl Storage {
    pub fn open_default() -> Result<Self, String> {
        let base = dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Filo");
        Self::open_in_dir(base)
    }

    pub fn open_in_dir(base_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&base_dir).map_err(|e| {
            format!(
                "Failed to create Filo data directory '{}': {}",
                base_dir.display(),
                e
            )
        })?;
        let db_path = base_dir.join("filo.db");
        let conn = Connection::open(&db_path)
            .map_err(|e| format!("Failed to open SQLite db '{}': {}", db_path.display(), e))?;

        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            CREATE TABLE IF NOT EXISTS activity_log (
                id TEXT PRIMARY KEY,
                timestamp TEXT NOT NULL,
                folder_id TEXT NOT NULL,
                folder_name TEXT NOT NULL,
                rule_id TEXT NOT NULL,
                rule_name TEXT NOT NULL,
                action_type TEXT NOT NULL,
                source_path TEXT NOT NULL,
                target_path TEXT,
                status TEXT NOT NULL,
                message TEXT NOT NULL,
                can_undo INTEGER NOT NULL DEFAULT 0,
                undone INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_activity_timestamp ON activity_log(timestamp DESC);
            CREATE TABLE IF NOT EXISTS seen_files (
                folder_id TEXT NOT NULL,
                file_path TEXT NOT NULL,
                first_seen_at TEXT NOT NULL,
                PRIMARY KEY (folder_id, file_path)
            );
            CREATE TABLE IF NOT EXISTS extracted_text_cache (
                path_key TEXT PRIMARY KEY,
                size_bytes INTEGER NOT NULL,
                modified_ns INTEGER NOT NULL,
                ocr_used INTEGER NOT NULL DEFAULT 0,
                ocr_max_pages INTEGER NOT NULL DEFAULT 0,
                text_content TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_extracted_text_updated ON extracted_text_cache(updated_at DESC);
            ",
        )
        .map_err(|e| format!("Failed to initialize SQLite schema: {}", e))?;

        Ok(Self {
            base_dir,
            conn: Mutex::new(conn),
        })
    }

    pub fn config_path(&self) -> PathBuf {
        self.base_dir.join("rules.json")
    }

    pub fn load_config(&self) -> Result<AppConfig, String> {
        let path = self.config_path();
        if !path.exists() {
            let cfg = AppConfig::default();
            self.save_config(&cfg)?;
            return Ok(cfg);
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read config '{}': {}", path.display(), e))?;
        serde_json::from_str::<AppConfig>(&raw)
            .map_err(|e| format!("Failed to parse config '{}': {}", path.display(), e))
    }

    pub fn save_config(&self, config: &AppConfig) -> Result<(), String> {
        let path = self.config_path();
        let tmp = self.base_dir.join("rules.json.tmp");
        let json = serde_json::to_string_pretty(config)
            .map_err(|e| format!("Failed to serialize config: {}", e))?;
        fs::write(&tmp, json)
            .map_err(|e| format!("Failed to write temp config '{}': {}", tmp.display(), e))?;
        if path.exists() {
            let _ = fs::remove_file(&path);
        }
        fs::rename(&tmp, &path)
            .map_err(|e| format!("Failed to finalize config '{}': {}", path.display(), e))
    }

    pub fn get_added_at_readonly(
        &self,
        folder_id: &str,
        file_path: &Path,
    ) -> Option<DateTime<Utc>> {
        let key = normalize_path_key(file_path);
        let conn = self.conn.lock().ok()?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT first_seen_at FROM seen_files WHERE folder_id = ?1 AND file_path = ?2",
                params![folder_id, key],
                |row| row.get(0),
            )
            .ok();

        existing
            .and_then(|ts| DateTime::parse_from_rfc3339(&ts).ok())
            .map(|dt| dt.with_timezone(&Utc))
    }

    pub fn get_or_record_added_at_batch(
        &self,
        folder_id: &str,
        paths: &[PathBuf],
    ) -> HashMap<PathBuf, DateTime<Utc>> {
        let mut out = HashMap::with_capacity(paths.len());
        if paths.is_empty() {
            return out;
        }

        let Ok(mut conn) = self.conn.lock() else {
            return out;
        };

        let mut existing_map: HashMap<String, DateTime<Utc>> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT file_path, first_seen_at FROM seen_files WHERE folder_id = ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![folder_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            }) {
                for row in rows.flatten() {
                    if let Ok(dt) = DateTime::parse_from_rfc3339(&row.1) {
                        existing_map.insert(row.0, dt.with_timezone(&Utc));
                    }
                }
            }
        }

        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let mut missing_keys = Vec::new();

        for p in paths {
            let key = normalize_path_key(p);
            if let Some(dt) = existing_map.get(&key) {
                out.insert(p.clone(), *dt);
            } else {
                out.insert(p.clone(), now);
                missing_keys.push(key);
            }
        }

        if !missing_keys.is_empty() {
            if let Ok(tx) = conn.transaction() {
                if let Ok(mut ins) = tx.prepare(
                    "INSERT OR IGNORE INTO seen_files (folder_id, file_path, first_seen_at) VALUES (?1, ?2, ?3)",
                ) {
                    for key in missing_keys {
                        let _ = ins.execute(params![folder_id, key, now_str]);
                    }
                }
                let _ = tx.commit();
            }
        }

        out
    }

    pub fn record_or_get_added_at(
        &self,
        folder_id: &str,
        file_path: &Path,
    ) -> Result<DateTime<Utc>, String> {
        let key = normalize_path_key(file_path);
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let existing: Option<String> = conn
            .query_row(
                "SELECT first_seen_at FROM seen_files WHERE folder_id = ?1 AND file_path = ?2",
                params![folder_id, key],
                |row| row.get(0),
            )
            .ok();

        if let Some(ts) = existing {
            if let Ok(dt) = DateTime::parse_from_rfc3339(&ts) {
                return Ok(dt.with_timezone(&Utc));
            }
        }

        let now = Utc::now();
        let now_str = now.to_rfc3339();
        conn.execute(
            "INSERT OR REPLACE INTO seen_files (folder_id, file_path, first_seen_at) VALUES (?1, ?2, ?3)",
            params![folder_id, key, now_str],
        )
        .map_err(|e| format!("Failed to record seen file: {}", e))?;

        Ok(now)
    }

    pub fn insert_activity(&self, entry: &ActivityEntry) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute(
            "INSERT INTO activity_log (
                id, timestamp, folder_id, folder_name, rule_id, rule_name,
                action_type, source_path, target_path, status, message, can_undo, undone
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                entry.id,
                entry.timestamp,
                entry.folder_id,
                entry.folder_name,
                entry.rule_id,
                entry.rule_name,
                entry.action_type,
                entry.source_path,
                entry.target_path,
                entry.status,
                entry.message,
                if entry.can_undo { 1 } else { 0 },
                if entry.undone { 1 } else { 0 },
            ],
        )
        .map_err(|e| format!("Failed to insert activity entry: {}", e))?;
        Ok(())
    }

    pub fn list_activity(&self, limit: usize) -> Result<Vec<ActivityEntry>, String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        let mut stmt = conn
            .prepare(
                "SELECT id, timestamp, folder_id, folder_name, rule_id, rule_name,
                        action_type, source_path, target_path, status, message, can_undo, undone
                 FROM activity_log
                 ORDER BY timestamp DESC
                 LIMIT ?1",
            )
            .map_err(|e| format!("Failed to prepare activity query: {}", e))?;

        let rows = stmt
            .query_map(params![limit as i64], |row| {
                Ok(ActivityEntry {
                    id: row.get(0)?,
                    timestamp: row.get(1)?,
                    folder_id: row.get(2)?,
                    folder_name: row.get(3)?,
                    rule_id: row.get(4)?,
                    rule_name: row.get(5)?,
                    action_type: row.get(6)?,
                    source_path: row.get(7)?,
                    target_path: row.get(8)?,
                    status: row.get(9)?,
                    message: row.get(10)?,
                    can_undo: row.get::<_, i64>(11)? != 0,
                    undone: row.get::<_, i64>(12)? != 0,
                })
            })
            .map_err(|e| format!("Failed to query activity: {}", e))?;

        let mut list = Vec::new();
        for item in rows {
            list.push(item.map_err(|e| format!("Failed to read activity row: {}", e))?);
        }
        Ok(list)
    }

    pub fn clear_activity(&self) -> Result<(), String> {
        let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
        conn.execute("DELETE FROM activity_log", [])
            .map_err(|e| format!("Failed to clear activity log: {}", e))?;
        Ok(())
    }

    pub fn undo_activity(&self, id: &str) -> Result<ActivityEntry, String> {
        let entry = {
            let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
            conn.query_row(
                "SELECT id, timestamp, folder_id, folder_name, rule_id, rule_name,
                        action_type, source_path, target_path, status, message, can_undo, undone
                 FROM activity_log WHERE id = ?1",
                params![id],
                |row| {
                    Ok(ActivityEntry {
                        id: row.get(0)?,
                        timestamp: row.get(1)?,
                        folder_id: row.get(2)?,
                        folder_name: row.get(3)?,
                        rule_id: row.get(4)?,
                        rule_name: row.get(5)?,
                        action_type: row.get(6)?,
                        source_path: row.get(7)?,
                        target_path: row.get(8)?,
                        status: row.get(9)?,
                        message: row.get(10)?,
                        can_undo: row.get::<_, i64>(11)? != 0,
                        undone: row.get::<_, i64>(12)? != 0,
                    })
                },
            )
            .map_err(|_| format!("Activity entry '{}' not found", id))?
        };

        if !entry.can_undo {
            return Err("This action cannot be undone".to_string());
        }
        if entry.undone {
            return Err("This action was already undone".to_string());
        }

        let target_str = entry
            .target_path
            .as_deref()
            .ok_or_else(|| "Missing target path for undo".to_string())?;
        let current_target = PathBuf::from(target_str);
        let original_source = PathBuf::from(&entry.source_path);

        match entry.action_type.as_str() {
            "move" | "rename" | "sortIntoSubfolder" => {
                if !current_target.exists() {
                    return Err(format!(
                        "Cannot undo: '{}' no longer exists",
                        current_target.display()
                    ));
                }
                if let Some(parent) = original_source.parent() {
                    fs::create_dir_all(parent).map_err(|e| {
                        format!(
                            "Failed to recreate original directory '{}': {}",
                            parent.display(),
                            e
                        )
                    })?;
                }
                let restore_path = if original_source.exists() {
                    crate::engine::executor::unique_path(&original_source)
                } else {
                    original_source.clone()
                };
                crate::engine::executor::move_path(&current_target, &restore_path)?;
            }
            "copy" => {
                if current_target.exists() {
                    if current_target.is_dir() {
                        fs::remove_dir_all(&current_target)
                            .map_err(|e| format!("Failed to remove copied folder: {}", e))?;
                    } else {
                        fs::remove_file(&current_target)
                            .map_err(|e| format!("Failed to remove copied file: {}", e))?;
                    }
                }
            }
            other => {
                return Err(format!("Undo is not supported for action '{}'", other));
            }
        }

        {
            let conn = self.conn.lock().map_err(|_| "DB mutex poisoned".to_string())?;
            conn.execute(
                "UPDATE activity_log SET undone = 1, can_undo = 0 WHERE id = ?1",
                params![id],
            )
            .map_err(|e| format!("Failed to update activity undo flag: {}", e))?;
        }

        let undo_record = ActivityEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            folder_id: entry.folder_id.clone(),
            folder_name: entry.folder_name.clone(),
            rule_id: entry.rule_id.clone(),
            rule_name: entry.rule_name.clone(),
            action_type: "undo".to_string(),
            source_path: target_str.to_string(),
            target_path: Some(entry.source_path.clone()),
            status: "undone".to_string(),
            message: format!("Reverted {} back to original location", entry.action_type),
            can_undo: false,
            undone: true,
        };
        self.insert_activity(&undo_record)?;

        Ok(undo_record)
    }

    pub fn get_cached_text(
        &self,
        path: &Path,
        size_bytes: u64,
        modified_ns: i64,
        allow_ocr: bool,
        ocr_max_pages: u32,
    ) -> Option<(String, bool)> {
        let key = normalize_path_key(path);
        let conn = self.conn.lock().ok()?;
        let row: (i64, i64, i64, i64, String) = conn
            .query_row(
                "SELECT size_bytes, modified_ns, ocr_used, ocr_max_pages, text_content
                 FROM extracted_text_cache
                 WHERE path_key = ?1",
                params![key],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .ok()?;

        let (stored_size, stored_mod, ocr_used_i, stored_max_pages, text) = row;
        if stored_size != size_bytes as i64 || stored_mod != modified_ns {
            return None;
        }
        // If previously cached without OCR and empty, re-try once OCR is enabled
        if ocr_used_i == 0 && text.trim().is_empty() && allow_ocr {
            return None;
        }
        // If user raised the OCR page cap and previous OCR ran at a lower limit, re-run
        if ocr_used_i != 0 && allow_ocr && stored_max_pages < ocr_max_pages as i64 {
            return None;
        }
        Some((text, ocr_used_i != 0))
    }

    pub fn put_cached_text(
        &self,
        path: &Path,
        size_bytes: u64,
        modified_ns: i64,
        ocr_used: bool,
        ocr_max_pages: u32,
        text: &str,
    ) {
        let key = normalize_path_key(path);
        let capped = truncate_utf8_bytes(text, 512 * 1024);
        let now_str = Utc::now().to_rfc3339();

        let Ok(conn) = self.conn.lock() else {
            return;
        };
        let _ = conn.execute(
            "INSERT OR REPLACE INTO extracted_text_cache
             (path_key, size_bytes, modified_ns, ocr_used, ocr_max_pages, text_content, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                key,
                size_bytes as i64,
                modified_ns,
                if ocr_used { 1i64 } else { 0i64 },
                ocr_max_pages as i64,
                capped,
                now_str,
            ],
        );

        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM extracted_text_cache", [], |r| r.get(0))
            .unwrap_or(0);
        if count > 5000 {
            let _ = conn.execute(
                "DELETE FROM extracted_text_cache
                 WHERE path_key NOT IN (
                     SELECT path_key FROM extracted_text_cache
                     ORDER BY updated_at DESC
                     LIMIT 4500
                 )",
                [],
            );
        }
    }
}

fn truncate_utf8_bytes(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn normalize_path_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn config_round_trip_and_undo_move() {
        let dir = tempdir().unwrap();
        let store = Storage::open_in_dir(dir.path().to_path_buf()).unwrap();

        let cfg = AppConfig::default();
        store.save_config(&cfg).unwrap();
        let loaded = store.load_config().unwrap();
        assert_eq!(loaded.version, 1);

        let src_dir = dir.path().join("src");
        let dst_dir = dir.path().join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let src_file = src_dir.join("note.txt");
        let dst_file = dst_dir.join("note.txt");
        fs::write(&dst_file, b"hello filo").unwrap();

        let entry = ActivityEntry {
            id: "act-1".into(),
            timestamp: Utc::now().to_rfc3339(),
            folder_id: "f1".into(),
            folder_name: "Test".into(),
            rule_id: "r1".into(),
            rule_name: "Move text".into(),
            action_type: "move".into(),
            source_path: src_file.to_string_lossy().to_string(),
            target_path: Some(dst_file.to_string_lossy().to_string()),
            status: "success".into(),
            message: "Moved note.txt".into(),
            can_undo: true,
            undone: false,
        };
        store.insert_activity(&entry).unwrap();

        let undone = store.undo_activity("act-1").unwrap();
        assert_eq!(undone.status, "undone");
        assert!(src_file.exists());
        assert!(!dst_file.exists());

        // Second undo must be rejected
        assert!(store.undo_activity("act-1").is_err());
    }

    #[test]
    fn batch_added_at_reads_existing_and_inserts_new() {
        let dir = tempdir().unwrap();
        let store = Storage::open_in_dir(dir.path().to_path_buf()).unwrap();
        let p1 = dir.path().join("a.txt");
        let p2 = dir.path().join("b.txt");
        let first = store.record_or_get_added_at("f1", &p1).unwrap();

        let batch = store.get_or_record_added_at_batch("f1", &[p1.clone(), p2.clone()]);
        assert_eq!(batch.len(), 2);
        assert_eq!(batch.get(&p1), Some(&first));
        assert!(batch.contains_key(&p2));
        assert!(store.get_added_at_readonly("f1", &p2).is_some());
    }

    #[test]
    fn extracted_text_cache_hits_and_invalidates_correctly() {
        let dir = tempdir().unwrap();
        let store = Storage::open_in_dir(dir.path().to_path_buf()).unwrap();
        let pdf = dir.path().join("invoice.pdf");

        store.put_cached_text(&pdf, 1024, 1000, false, 0, "");
        // Non-OCR empty entry should miss when allow_ocr = true
        assert!(store.get_cached_text(&pdf, 1024, 1000, true, 3).is_none());
        // Non-OCR empty entry should hit when allow_ocr = false
        assert_eq!(
            store.get_cached_text(&pdf, 1024, 1000, false, 3),
            Some((String::new(), false))
        );

        store.put_cached_text(&pdf, 1024, 1000, true, 3, "Invoice #42");
        assert_eq!(
            store.get_cached_text(&pdf, 1024, 1000, true, 3),
            Some(("Invoice #42".to_string(), true))
        );
        // Raising page cap invalidates previous OCR cache
        assert!(store.get_cached_text(&pdf, 1024, 1000, true, 5).is_none());
        // Size or mtime change invalidates cache
        assert!(store.get_cached_text(&pdf, 2048, 1000, true, 3).is_none());
        assert!(store.get_cached_text(&pdf, 1024, 2000, true, 3).is_none());
    }
}
