use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryPreset {
    pub id: i64,
    pub name: String,
    pub query_text: String,
    pub created_at: i64,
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
             );",
        )?;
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
}
