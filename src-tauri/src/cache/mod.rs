pub mod l1;
pub mod l2;

use std::path::Path;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

use crate::error::AppResult;
use crate::models::{CacheKey, CachedImage};
use l1::{L1Cache, DEFAULT_L1_MAX_BYTES};
use l2::{L2Cache, DEFAULT_L2_MAX_BYTES};

/// Origin of a cache lookup or proxy fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheHitSource {
    L1,
    L2,
    Network,
}

impl CacheHitSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::L1 => "L1",
            Self::L2 => "L2",
            Self::Network => "NETWORK",
        }
    }
}

/// Two-tier image cache: L1 bounded in-memory LRU (`moka`) + L2 SQLite-indexed disk blobs.
///
/// Lookup order: `L1 Memory -> L2 Disk (promotes to L1) -> Network`.
#[derive(Clone)]
pub struct TwoTierCache {
    pub l1: L1Cache,
    pub l2: L2Cache,
}

impl TwoTierCache {
    pub fn new(cache_dir: &Path, l1_max_bytes: u64, l2_max_bytes: u64) -> AppResult<Self> {
        let l1 = L1Cache::new(l1_max_bytes);
        let l2 = L2Cache::open(cache_dir, l2_max_bytes)?;
        Ok(Self { l1, l2 })
    }

    pub fn with_defaults(cache_dir: &Path) -> AppResult<Self> {
        Self::new(cache_dir, DEFAULT_L1_MAX_BYTES, DEFAULT_L2_MAX_BYTES)
    }

    /// Looks up `key` in L1, falling back to L2 and promoting L2 hits into L1.
    pub async fn get(&self, key: &CacheKey) -> AppResult<Option<CachedImage>> {
        Ok(self.get_with_source(key).await?.map(|(img, _)| img))
    }

    /// Looks up `key` in L1/L2 and returns the payload paired with its hit source.
    pub async fn get_with_source(
        &self,
        key: &CacheKey,
    ) -> AppResult<Option<(CachedImage, CacheHitSource)>> {
        let storage_key = key.as_storage_key();

        if let Some(hit) = self.l1.get(&storage_key).await {
            return Ok(Some((hit, CacheHitSource::L1)));
        }

        if let Some(disk_hit) = self.l2.get(&storage_key).await? {
            self.l1.insert(storage_key, disk_hit.clone()).await;
            return Ok(Some((disk_hit, CacheHitSource::L2)));
        }

        Ok(None)
    }

    /// Stores `image` in both L1 memory and L2 disk cache.
    pub async fn put(&self, key: &CacheKey, image: &CachedImage) -> AppResult<()> {
        let storage_key = key.as_storage_key();
        self.l1.insert(storage_key.clone(), image.clone()).await;
        self.l2.put(&storage_key, key.illust_id, image).await?;
        Ok(())
    }

    /// Fast check whether `key` is present in L1 or L2 without reading disk bytes.
    pub async fn contains(&self, key: &CacheKey) -> AppResult<bool> {
        let storage_key = key.as_storage_key();
        if self.l1.get(&storage_key).await.is_some() {
            return Ok(true);
        }
        self.l2.contains(&storage_key)
    }

    pub fn spawn_eviction_worker(&self, interval: Duration, cancel: CancellationToken) {
        self.l2.spawn_eviction_worker(interval, cancel);
    }

    pub fn spawn_startup_warmup(&self, limit: usize) {
        let l1 = self.l1.clone();
        let l2 = self.l2.clone();
        tauri::async_runtime::spawn(async move {
            l2.warm_recent_to_l1(&l1, limit).await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SizeTier;
    use bytes::Bytes;
    use tempfile::TempDir;

    fn sample_image(data: &[u8]) -> CachedImage {
        CachedImage {
            bytes: Bytes::from(data.to_vec()),
            content_type: "image/jpeg".to_owned(),
        }
    }

    #[tokio::test]
    async fn l1_l2_lookup_and_promotion() {
        let dir = TempDir::new().unwrap();
        let cache = TwoTierCache::new(dir.path(), 1024 * 1024, 10 * 1024 * 1024).unwrap();
        let key = CacheKey::new(1001, 0, SizeTier::Large);
        let img = sample_image(b"hello-pximg-payload");

        // Miss initially
        assert!(cache.get(&key).await.unwrap().is_none());

        // Put populates both L1 and L2
        cache.put(&key, &img).await.unwrap();
        let hit1 = cache.get(&key).await.unwrap().expect("should hit L1");
        assert_eq!(hit1.bytes, img.bytes);

        // Invalidate L1 -> should still hit L2 and promote back to L1
        cache.l1.invalidate(&key.as_storage_key()).await;
        assert!(cache.l1.get(&key.as_storage_key()).await.is_none());

        let hit2 = cache.get(&key).await.unwrap().expect("should hit L2");
        assert_eq!(hit2.bytes, img.bytes);
        assert!(
            cache.l1.get(&key.as_storage_key()).await.is_some(),
            "L2 hit must promote entry back into L1"
        );
    }

    #[tokio::test]
    async fn l2_lru_eviction_respects_recency() {
        let dir = TempDir::new().unwrap();
        // L2 max capacity = 25 bytes; each entry is 10 bytes.
        let cache = TwoTierCache::new(dir.path(), 1024, 25).unwrap();

        let k1 = CacheKey::new(1, 0, SizeTier::Medium);
        let k2 = CacheKey::new(2, 0, SizeTier::Medium);
        let k3 = CacheKey::new(3, 0, SizeTier::Medium);

        cache.l2.put(&k1.as_storage_key(), 1, &sample_image(b"0123456789")).await.unwrap();
        cache.l2.put(&k2.as_storage_key(), 2, &sample_image(b"abcdefghij")).await.unwrap();

        // Touch k1 so k2 becomes the least recently used.
        assert!(cache.l2.get(&k1.as_storage_key()).await.unwrap().is_some());

        // Inserting k3 pushes total to 30 > 25, so k2 must be evicted while k1 & k3 remain.
        cache.l2.put(&k3.as_storage_key(), 3, &sample_image(b"klmnopqrst")).await.unwrap();

        assert!(cache.l2.total_bytes().unwrap() <= 25);
        assert!(cache.l2.get(&k1.as_storage_key()).await.unwrap().is_some(), "k1 was recently accessed");
        assert!(cache.l2.get(&k2.as_storage_key()).await.unwrap().is_none(), "k2 should be evicted");
        assert!(cache.l2.get(&k3.as_storage_key()).await.unwrap().is_some(), "k3 was just inserted");
    }

    #[tokio::test]
    async fn l1_bounded_capacity_evicts_excess() {
        let dir = TempDir::new().unwrap();
        // L1 cap = 20 bytes
        let cache = TwoTierCache::new(dir.path(), 20, 1024 * 1024).unwrap();

        for id in 1..=10u64 {
            let key = CacheKey::new(id, 0, SizeTier::SquareMedium);
            cache.l1.insert(key.as_storage_key(), sample_image(b"1234567890")).await;
        }
        // moka processes pending maintenance tasks on run_pending_tasks / sync
        tokio::task::yield_now().await;
        assert!(cache.l1.weighted_size() <= 20);
    }

    #[tokio::test]
    async fn l2_running_total_bytes_tracks_insert_replace_and_evict() {
        let dir = TempDir::new().unwrap();
        let cache = TwoTierCache::new(dir.path(), 1024, 25).unwrap();
        assert_eq!(cache.l2.total_bytes().unwrap(), 0);

        cache.l2.put("k1", 1, &sample_image(b"1234567890")).await.unwrap();
        assert_eq!(cache.l2.total_bytes().unwrap(), 10);

        // Replace k1 with smaller payload (4 bytes)
        cache.l2.put("k1", 1, &sample_image(b"abcd")).await.unwrap();
        assert_eq!(cache.l2.total_bytes().unwrap(), 4);

        // Insert k2 (10 bytes) + k3 (15 bytes) -> 29 > 25 -> evicts k1 (4) -> 25
        cache.l2.put("k2", 2, &sample_image(b"0123456789")).await.unwrap();
        cache.l2.put("k3", 3, &sample_image(b"0123456789abcde")).await.unwrap();
        assert_eq!(cache.l2.total_bytes().unwrap(), 25);
    }

    #[tokio::test]
    async fn l2_weighted_eviction_protects_medium_over_original() {
        let dir = TempDir::new().unwrap();
        let cache = TwoTierCache::new(dir.path(), 1024, 25).unwrap();

        let med = CacheKey::new(10, 0, SizeTier::Medium).as_storage_key();
        let orig = CacheKey::new(10, 0, SizeTier::Original).as_storage_key();
        let large = CacheKey::new(11, 0, SizeTier::Large).as_storage_key();

        // Insert medium first, then original slightly later; total 20 <= 25
        cache.l2.put(&med, 10, &sample_image(b"0123456789")).await.unwrap();
        cache.l2.put(&orig, 10, &sample_image(b"abcdefghij")).await.unwrap();

        // Insert large (10 bytes) -> 30 > 25 -> weighted eviction must drop original, keeping medium!
        cache.l2.put(&large, 11, &sample_image(b"klmnopqrst")).await.unwrap();

        assert!(cache.l2.get(&med).await.unwrap().is_some(), "medium must be protected");
        assert!(cache.l2.get(&orig).await.unwrap().is_none(), "original should be evicted first");
        assert!(cache.l2.get(&large).await.unwrap().is_some(), "large must remain");
    }
}
