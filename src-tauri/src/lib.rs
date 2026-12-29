pub mod api;
pub mod cache;
pub mod commands;
pub mod error;
pub mod models;
pub mod prefetch;
pub mod proxy;
pub mod query;

use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};
use tokio_util::sync::CancellationToken;

use api::PixivClient;
use cache::TwoTierCache;
use prefetch::{PrefetchManager, DEFAULT_PREFETCH_CONCURRENCY};
use proxy::client::build_http_client;
use proxy::{handle_pximg_request, ImageProxy};
use query::QueryPresetStore;

pub struct AppState {
    pub proxy: Arc<ImageProxy>,
    pub pixiv: Arc<PixivClient>,
    pub presets: QueryPresetStore,
    pub prefetcher: Arc<PrefetchManager>,
    pub cancel_token: CancellationToken,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let http_client = build_http_client().expect("failed to build reqwest HTTP/2 client");
    let pixiv_client = Arc::new(PixivClient::new(http_client.clone()));

    tauri::Builder::default()
        .setup(move |app| {
            let cache_dir = app
                .path()
                .app_cache_dir()
                .expect("failed to resolve app cache dir")
                .join("images");

            let cache = TwoTierCache::with_defaults(&cache_dir)
                .expect("failed to initialize L1/L2 image cache");

            let data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            let presets = QueryPresetStore::open(&data_dir.join("queries.sqlite"))
                .expect("failed to initialize query presets store");

            let cancel_token = CancellationToken::new();
            cache.spawn_eviction_worker(Duration::from_secs(60), cancel_token.clone());

            let proxy = Arc::new(ImageProxy::new(http_client, cache));
            let prefetcher = PrefetchManager::new(Arc::clone(&proxy), DEFAULT_PREFETCH_CONCURRENCY);
            let app_handle = app.handle().clone();
            prefetcher.set_progress_callback(Arc::new(move |evt| {
                let _ = app_handle.emit("prefetch-progress", evt);
            }));
            prefetcher.spawn_worker(cancel_token.clone());

            app.manage(AppState {
                proxy,
                pixiv: pixiv_client,
                presets,
                prefetcher,
                cancel_token,
            });

            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("pximg", |ctx, request, responder| {
            let proxy = Arc::clone(&ctx.app_handle().state::<AppState>().proxy);
            tauri::async_runtime::spawn(async move {
                let response = handle_pximg_request(proxy, request).await;
                responder.respond(response);
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_cache_stats,
            commands::save_credentials,
            commands::get_auth_status,
            commands::clear_credentials,
            commands::test_connection,
            commands::start_browser_pkce_login,
            commands::complete_browser_pkce_login,
            commands::search_illusts,
            commands::get_recommended_illusts,
            commands::get_ranking_illusts,
            commands::get_user_bookmarks,
            commands::get_illust_detail,
            commands::get_related_illusts,
            commands::set_bookmark,
            commands::get_illust_comments,
            commands::build_server_query,
            commands::filter_artworks_local,
            commands::list_query_presets,
            commands::save_query_preset,
            commands::delete_query_preset,
            commands::prefetch_post_window,
            commands::cancel_post_prefetch,
            commands::get_post_cache_status,
            commands::set_prefetch_concurrency,
            commands::get_prefetch_concurrency,
            commands::prefetch_low_priority,
            commands::run_cache_eviction,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
