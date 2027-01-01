use bytes::Bytes;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};

use crate::error::AppResult;
use crate::models::CachedImage;

/// Default L2 disk cache capacity: 5 GiB.
pub const DEFAULT_L2_MAX_BYTES: u64 = 5 * 1024 * 1024 * 1024;

#[derive(Clone)]
pub struct L2Cache {
    db: Arc<Mutex<Connection>>,
    blobs_dir: PathBuf,
    max_bytes: Arc<AtomicU64>,
    total_size_bytes: Arc<AtomicU64>,
    dirty: Arc<AtomicBool>,
    tmp_seq: Arc<AtomicU64>,
}

impl L2Cache {
    /// Opens (or initializes) the SQLite WAL index and blob directory under `cache_dir`.
    pub fn open(cache_dir: &Path, max_bytes: u64) -> AppResult<Self> {
        std::fs::create_dir_all(cache_dir)?;
        let blobs_dir = cache_dir.join("blobs");
        std::fs::create_dir_all(&blobs_dir)?;

        // Clean up any orphaned .tmp files left behind by an interrupted write.
        if let Ok(entries) = std::fs::read_dir(&blobs_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("tmp") {
                    let _ = std::fs::remove_file(path);
                }
            }
        }

        let db_path = cache_dir.join("cache_index.sqlite");
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;
             CREATE TABLE IF NOT EXISTS cache_entries (
                 key TEXT PRIMARY KEY,
                 file_path TEXT NOT NULL,
                 size_bytes INTEGER NOT NULL,
                 last_accessed_at INTEGER NOT NULL,
                 content_type TEXT NOT NULL,
                 illust_id INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS idx_cache_last_accessed
                 ON cache_entries(last_accessed_at ASC);",
        )?;

        let initial_total: i64 = conn.query_row(
            "SELECT COALESCE(SUM(size_bytes), 0) FROM cache_entries",
            [],
            |r| r.get(0),
        )?;

        Ok(Self {
            db: Arc::new(Mutex::new(conn)),
            blobs_dir,
            max_bytes: Arc::new(AtomicU64::new(max_bytes)),
            total_size_bytes: Arc::new(AtomicU64::new(initial_total.max(0) as u64)),
            dirty: Arc::new(AtomicBool::new(false)),
            tmp_seq: Arc::new(AtomicU64::new(0)),
        })
    }

    pub fn set_max_bytes(&self, max_bytes: u64) {
        self.max_bytes.store(max_bytes, Ordering::Relaxed);
        self.dirty.store(true, Ordering::Relaxed);
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes.load(Ordering::Relaxed)
    }

    /// Looks up an entry in SQLite, reads the blob from disk, and bumps `last_accessed_at`.
    pub async fn get(&self, key: &str) -> AppResult<Option<CachedImage>> {
        let lookup = {
            let db = self.db.lock().expect("sqlite mutex poisoned");
            let row: Option<(String, String)> = db
                .query_row(
                    "SELECT file_path, content_type FROM cache_entries WHERE key = ?1",
                    params![key],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;

            if let Some((ref file_path, _)) = row {
                let now = now_nanos();
                let _ = db.execute(
                    "UPDATE cache_entries SET last_accessed_at = ?1 WHERE key = ?2",
                    params![now, key],
                );
                let _ = file_path;
            }
            row
        };

        let Some((rel_path, content_type)) = lookup else {
            return Ok(None);
        };

        let full_path = self.blobs_dir.join(&rel_path);
        match tokio::fs::read(&full_path).await {
            Ok(data) => Ok(Some(CachedImage {
                bytes: Bytes::from(data),
                content_type,
            })),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Stale index entry whose blob was removed externally; clean it up.
                let db = self.db.lock().expect("sqlite mutex poisoned");
                let old_sz: Option<i64> = db
                    .query_row(
                        "SELECT size_bytes FROM cache_entries WHERE key = ?1",
                        params![key],
                        |r| r.get(0),
                    )
                    .optional()?;
                let _ = db.execute("DELETE FROM cache_entries WHERE key = ?1", params![key]);
                if let Some(sz) = old_sz {
                    self.sub_total_bytes(sz.max(0) as u64);
                }
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Persists an image blob to disk and records it in SQLite, evicting LRU entries if needed.
    pub async fn put(&self, key: &str, illust_id: u64, image: &CachedImage) -> AppResult<()> {
        let sanitized = sanitize_key(key);
        let file_name = format!("{sanitized}.bin");
        let full_path = self.blobs_dir.join(&file_name);
        let seq = self.tmp_seq.fetch_add(1, Ordering::Relaxed);
        let tmp_path = self.blobs_dir.join(format!("{sanitized}.{seq}.tmp"));

        tokio::fs::write(&tmp_path, &image.bytes).await?;
        tokio::fs::rename(&tmp_path, &full_path).await?;

        let size_bytes = image.bytes.len() as i64;
        let now = now_nanos();

        let old_size: Option<i64> = {
            let db = self.db.lock().expect("sqlite mutex poisoned");
            let prev: Option<i64> = db
                .query_row(
                    "SELECT size_bytes FROM cache_entries WHERE key = ?1",
                    params![key],
                    |r| r.get(0),
                )
                .optional()?;
            db.execute(
                "INSERT INTO cache_entries (key, file_path, size_bytes, last_accessed_at, content_type, illust_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                 ON CONFLICT(key) DO UPDATE SET
                     file_path = excluded.file_path,
                     size_bytes = excluded.size_bytes,
                     last_accessed_at = excluded.last_accessed_at,
                     content_type = excluded.content_type,
                     illust_id = excluded.illust_id",
                params![
                    key,
                    file_name,
                    size_bytes,
                    now,
                    image.content_type,
                    illust_id as i64,
                ],
            )?;
            prev
        };

        if let Some(prev) = old_size {
            self.sub_total_bytes(prev.max(0) as u64);
        }
        self.total_size_bytes
            .fetch_add(size_bytes.max(0) as u64, Ordering::Relaxed);
        self.dirty.store(true, Ordering::Relaxed);
        self.evict_if_needed().await?;
        Ok(())
    }

    fn sub_total_bytes(&self, amount: u64) {
        let _ = self
            .total_size_bytes
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |cur| {
                Some(cur.saturating_sub(amount))
            });
    }

    /// Returns `true` if `key` is indexed in SQLite without reading the blob from disk.
    pub fn contains(&self, key: &str) -> AppResult<bool> {
        let db = self.db.lock().expect("sqlite mutex poisoned");
        let exists: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM cache_entries WHERE key = ?1)",
            params![key],
            |r| r.get(0),
        )?;
        Ok(exists)
    }

    /// Returns the running total bytes tracked in `cache_entries` in O(1).
    pub fn total_bytes(&self) -> AppResult<u64> {
        Ok(self.total_size_bytes.load(Ordering::Relaxed))
    }

    /// Evicts least-recently-used entries until total disk usage is `<= self.max_bytes`.
    pub async fn evict_if_needed(&self) -> AppResult<usize> {
        let limit = self.max_bytes.load(Ordering::Relaxed);
        if self.total_size_bytes.load(Ordering::Relaxed) <= limit {
            return Ok(0);
        }

        // For real caches (>= 1 MiB), evict down to 95% of limit so subsequent writes
        // don't re-trigger a full SQLite scan on every single image put.
        let target_limit = if limit >= 1024 * 1024 {
            limit.saturating_mul(95) / 100
        } else {
            limit
        };

        let db_arc = Arc::clone(&self.db);
        let total_arc = Arc::clone(&self.total_size_bytes);
        let (to_delete, evicted_bytes): (Vec<(String, String)>, u64) =
            tokio::task::spawn_blocking(move || -> AppResult<(Vec<(String, String)>, u64)> {
                let mut db = db_arc.lock().expect("sqlite mutex poisoned");
                let mut total_u64 = total_arc.load(Ordering::Relaxed);
                if total_u64 <= limit {
                    return Ok((Vec::new(), 0));
                }

                let mut victims = Vec::new();
                let mut freed = 0u64;
                {
                    let mut stmt = db.prepare(
                        "SELECT key, file_path, size_bytes FROM cache_entries
                         ORDER BY (
                             last_accessed_at + CASE
                                 WHEN key LIKE '%_medium' AND key NOT LIKE '%_square_medium' THEN 43200000000000
                                 WHEN key LIKE '%_large' THEN 21600000000000
                                 WHEN key LIKE '%_square_medium' THEN 3600000000000
                                 ELSE 0
                             END
                         ) ASC",
                    )?;
                    let rows = stmt.query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, i64>(2)?,
                        ))
                    })?;

                    for row in rows {
                        if total_u64 <= target_limit {
                            break;
                        }
                        let (k, path, sz) = row?;
                        let sz_u64 = sz.max(0) as u64;
                        victims.push((k, path));
                        total_u64 = total_u64.saturating_sub(sz_u64);
                        freed = freed.saturating_add(sz_u64);
                    }
                }

                if !victims.is_empty() {
                    let tx = db.transaction()?;
                    {
                        let mut del = tx.prepare("DELETE FROM cache_entries WHERE key = ?1")?;
                        for (k, _) in &victims {
                            del.execute(params![k])?;
                        }
                    }
                    tx.commit()?;
                }
                Ok((victims, freed))
            })
            .await
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))??;

        if evicted_bytes > 0 {
            self.sub_total_bytes(evicted_bytes);
        }

        let count = to_delete.len();
        for (_, rel_path) in to_delete {
            let full_path = self.blobs_dir.join(rel_path);
            if let Err(e) = tokio::fs::remove_file(&full_path).await {
                if e.kind() != std::io::ErrorKind::NotFound {
                    warn!("Failed to remove evicted cache blob {:?}: {}", full_path, e);
                }
            }
        }

        if count > 0 {
            debug!("Evicted {} LRU entries from L2 disk cache", count);
        }
        Ok(count)
    }

    /// Spawns a background task that periodically enforces the L2 disk cache size limit.
    /// Skips SQLite queries completely when no new writes have occurred.
    pub fn spawn_eviction_worker(&self, interval: Duration, cancel: CancellationToken) {
        let cache = self.clone();
        tauri::async_runtime::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = ticker.tick() => {
                        if !cache.dirty.swap(false, Ordering::Relaxed) {
                            continue;
                        }
                        if let Err(e) = cache.evict_if_needed().await {
                            warn!("L2 background eviction error: {}", e);
                        }
                    }
                }
            }
        });
    }

    /// Asynchronously promotes the `limit` most recently accessed L2 entries into L1 on startup.
    pub async fn warm_recent_to_l1(&self, l1: &crate::cache::l1::L1Cache, limit: usize) {
        let rows: Vec<(String, String, String)> = {
            let db = self.db.lock().expect("sqlite mutex poisoned");
            let mut stmt = match db.prepare(
                "SELECT key, file_path, content_type FROM cache_entries ORDER BY last_accessed_at DESC LIMIT ?1",
            ) {
                Ok(s) => s,
                Err(_) => return,
            };
            let mapped = stmt.query_map(params![limit as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            });
            match mapped {
                Ok(iter) => iter.filter_map(Result::ok).collect(),
                Err(_) => return,
            }
        };

        for (key, rel_path, content_type) in rows {
            if let Ok(data) = tokio::fs::read(self.blobs_dir.join(rel_path)).await {
                l1.insert(
                    key,
                    CachedImage {
                        bytes: Bytes::from(data),
                        content_type,
                    },
                )
                .await;
            }
        }
    }
}

fn now_nanos() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .min(i64::MAX as u128) as i64
}

fn sanitize_key(key: &str) -> String {
    key.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}
