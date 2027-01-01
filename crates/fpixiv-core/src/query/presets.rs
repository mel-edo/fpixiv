use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::AppResult;
use crate::models::Artwork;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryPreset {
    pub id: i64,
    pub name: String,
    pub query_text: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub artwork: Artwork,
    #[serde(rename = "viewedAt")]
    pub viewed_at: i64,
}

/// SQLite-backed persistence for favorite/preset boolean tag queries.
#[derive(Clone)]
pub struct QueryPresetStore {
    db: Arc<Mutex<Connection>>,
}

impl QueryPresetStore {
    pub fn open(db_path: &Path) -> AppResult<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS query_presets (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL UNIQUE,
                 query_text TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS tag_aliases (
                 english_term TEXT PRIMARY KEY,
                 jp_tag TEXT NOT NULL,
                 created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS app_settings (
                 key TEXT PRIMARY KEY,
                 value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS view_history (
                 illust_id INTEGER PRIMARY KEY,
                 viewed_at INTEGER NOT NULL,
                 artwork_json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_view_history_at
                 ON view_history(viewed_at DESC);",
        )?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        for (en, jp) in [("kirara", "綺良々")] {
            let _ = conn.execute(
                "INSERT OR IGNORE INTO tag_aliases (english_term, jp_tag, created_at)
                 VALUES (?1, ?2, ?3)",
                params![en, jp, now],
            );
        }
        Ok(Self {
            db: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn list(&self) -> AppResult<Vec<QueryPreset>> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        let mut stmt = db.prepare(
            "SELECT id, name, query_text, created_at FROM query_presets ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(QueryPreset {
                id: r.get(0)?,
                name: r.get(1)?,
                query_text: r.get(2)?,
                created_at: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn save(&self, name: &str, query_text: &str) -> AppResult<QueryPreset> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute(
            "INSERT INTO query_presets (name, query_text, created_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(name) DO UPDATE SET
                 query_text = excluded.query_text,
                 created_at = excluded.created_at",
            params![name, query_text, now],
        )?;

        let id = db.query_row(
            "SELECT id FROM query_presets WHERE name = ?1",
            params![name],
            |r| r.get(0),
        )?;

        Ok(QueryPreset {
            id,
            name: name.to_owned(),
            query_text: query_text.to_owned(),
            created_at: now,
        })
    }

    pub fn delete(&self, id: i64) -> AppResult<()> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute("DELETE FROM query_presets WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn lookup_alias(&self, term: &str) -> AppResult<Option<String>> {
        let key = term.trim().to_ascii_lowercase();
        if key.is_empty() {
            return Ok(None);
        }
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        let res = db
            .query_row(
                "SELECT jp_tag FROM tag_aliases WHERE english_term = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(res)
    }

    pub fn save_alias(&self, english_term: &str, jp_tag: &str) -> AppResult<()> {
        let key = english_term.trim().to_ascii_lowercase();
        let val = jp_tag.trim();
        if key.is_empty() || val.is_empty() {
            return Ok(());
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute(
            "INSERT INTO tag_aliases (english_term, jp_tag, created_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(english_term) DO UPDATE SET
                 jp_tag = excluded.jp_tag,
                 created_at = excluded.created_at",
            params![key, val, now],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        let res = db
            .query_row(
                "SELECT value FROM app_settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()?;
        Ok(res)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute(
            "INSERT INTO app_settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn record_view_history(&self, artwork: &Artwork, viewed_at: i64) -> AppResult<()> {
        let json = serde_json::to_string(artwork)
            .map_err(|e| crate::error::AppError::Other(e.to_string()))?;
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute(
            "INSERT INTO view_history (illust_id, viewed_at, artwork_json)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(illust_id) DO UPDATE SET
                 viewed_at = excluded.viewed_at,
                 artwork_json = excluded.artwork_json",
            params![artwork.id as i64, viewed_at, json],
        )?;
        // Cap stored history at 1000 most recent entries.
        db.execute(
            "DELETE FROM view_history WHERE illust_id NOT IN (
                 SELECT illust_id FROM view_history ORDER BY viewed_at DESC LIMIT 1000
             )",
            [],
        )?;
        Ok(())
    }

    pub fn list_view_history(&self, limit: usize) -> AppResult<Vec<HistoryEntry>> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        let mut stmt = db.prepare(
            "SELECT viewed_at, artwork_json FROM view_history ORDER BY viewed_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (viewed_at, json) = row?;
            if let Ok(artwork) = serde_json::from_str::<Artwork>(&json) {
                out.push(HistoryEntry { artwork, viewed_at });
            }
        }
        Ok(out)
    }

    pub fn clear_view_history(&self) -> AppResult<()> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute("DELETE FROM view_history", [])?;
        Ok(())
    }

    pub fn delete_view_history_item(&self, illust_id: u64) -> AppResult<()> {
        let db = self.db.lock().expect("preset sqlite mutex poisoned");
        db.execute(
            "DELETE FROM view_history WHERE illust_id = ?1",
            params![illust_id as i64],
        )?;
        Ok(())
    }
}
