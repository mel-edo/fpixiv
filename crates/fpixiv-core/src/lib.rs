pub mod api;
pub mod cache;
pub mod download;
pub mod error;
pub mod models;
pub mod prefetch;
pub mod proxy;
pub mod query;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use directories::{ProjectDirs, UserDirs};
use tokio_util::sync::CancellationToken;

use api::PixivClient;
use cache::l1::DEFAULT_L1_MAX_BYTES;
use cache::l2::DEFAULT_L2_MAX_BYTES;
use cache::TwoTierCache;
use prefetch::{PrefetchManager, DEFAULT_PREFETCH_CONCURRENCY};
use proxy::client::build_http_client;
use proxy::ImageProxy;
use query::QueryPresetStore;

pub struct CoreContext {
    pub proxy: Arc<ImageProxy>,
    pub pixiv: Arc<PixivClient>,
    pub presets: QueryPresetStore,
    pub prefetcher: Arc<PrefetchManager>,
    pub cancel_token: CancellationToken,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub downloads_dir: PathBuf,
}

impl CoreContext {
    /// Initializes `CoreContext` inside an active Tokio runtime.
    pub async fn init() -> Result<Self, String> {
        let proj = ProjectDirs::from("com", "fpixiv", "fpixiv")
            .ok_or_else(|| "Failed to resolve OS project directories".to_owned())?;
        let data_dir = proj.data_dir().to_path_buf();
        let cache_dir = proj.cache_dir().join("images");
        let downloads_dir = UserDirs::new()
            .and_then(|u| u.download_dir().map(PathBuf::from))
            .unwrap_or_else(|| data_dir.join("downloads"));

        let http_client = build_http_client()
            .map_err(|e| format!("Failed to build reqwest HTTP/2 client: {e}"))?;
        let pixiv = Arc::new(PixivClient::new(http_client.clone()));
        pixiv
            .auth
            .set_fallback_path(data_dir.join("credentials.json"))
            .await;

        let presets = QueryPresetStore::open(&data_dir.join("queries.sqlite"))
            .map_err(|e| format!("Failed to open queries.sqlite: {e}"))?;

        let saved_l2_max = presets
            .get_setting("l2_max_bytes")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|&b| b >= 1024 * 1024 * 1024)
            .unwrap_or(DEFAULT_L2_MAX_BYTES);

        let saved_concurrency = presets
            .get_setting("prefetch_concurrency")
            .ok()
            .flatten()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(DEFAULT_PREFETCH_CONCURRENCY);

        let cache = TwoTierCache::new(&cache_dir, DEFAULT_L1_MAX_BYTES, saved_l2_max)
            .map_err(|e| format!("Failed to initialize L1/L2 cache: {e}"))?;

        let cancel_token = CancellationToken::new();
        cache.spawn_eviction_worker(Duration::from_secs(60), cancel_token.clone());
        cache.spawn_startup_warmup(40);

        let proxy = Arc::new(ImageProxy::new(http_client, cache));
        let prefetcher = PrefetchManager::new(Arc::clone(&proxy), saved_concurrency);
        prefetcher.spawn_worker(cancel_token.clone());

        Ok(Self {
            proxy,
            pixiv,
            presets,
            prefetcher,
            cancel_token,
            data_dir,
            cache_dir,
            downloads_dir,
        })
    }
}
