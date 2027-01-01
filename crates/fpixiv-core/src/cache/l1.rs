use moka::future::Cache;

use crate::models::CachedImage;

/// Default L1 memory cache capacity: 128 MiB (L2 disk cache backs older entries).
pub const DEFAULT_L1_MAX_BYTES: u64 = 128 * 1024 * 1024;

/// Bounded in-memory LRU cache backed by `moka::future::Cache`, weighted by payload byte size.
#[derive(Clone)]
pub struct L1Cache {
    inner: Cache<String, CachedImage>,
}

impl L1Cache {
    pub fn new(max_bytes: u64) -> Self {
        let inner = Cache::builder()
            .max_capacity(max_bytes)
            .weigher(|_key: &String, val: &CachedImage| -> u32 {
                // Ensure every entry has weight >= 1 and clamp to u32::MAX.
                val.bytes.len().clamp(1, u32::MAX as usize) as u32
            })
            .build();
        Self { inner }
    }

    pub async fn get(&self, key: &str) -> Option<CachedImage> {
        self.inner.get(key).await
    }

    pub async fn insert(&self, key: String, value: CachedImage) {
        self.inner.insert(key, value).await;
    }

    pub async fn invalidate(&self, key: &str) {
        self.inner.invalidate(key).await;
    }

    pub fn invalidate_all(&self) {
        self.inner.invalidate_all();
    }

    pub fn entry_count(&self) -> u64 {
        self.inner.entry_count()
    }

    pub fn weighted_size(&self) -> u64 {
        self.inner.weighted_size()
    }
}
