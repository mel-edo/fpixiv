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
use tauri_plugin_deep_link::DeepLinkExt;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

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
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let http_client = build_http_client().expect("failed to build reqwest HTTP/2 client");
    let pixiv_client = Arc::new(PixivClient::new(http_client.clone()));

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            for arg in argv {
                if arg.starts_with("pixiv://") {
                    handle_deep_link_url(app.clone(), arg);
                }
            }
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .setup(move |app| {
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            {
                if let Err(e) = app.deep_link().register_all() {
                    warn!("Failed to register pixiv:// deep-link handler: {}", e);
                }
            }

            let handle_for_link = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                for url in event.urls() {
                    let s = url.to_string();
                    if s.starts_with("pixiv://") {
                        handle_deep_link_url(handle_for_link.clone(), s);
                    }
                }
            });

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
            cache.spawn_startup_warmup(40);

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

            #[cfg(target_os = "linux")]
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.with_webview(|webview| {
                    use std::ffi::{c_char, c_void};
                    use webkit2gtk::{glib::translate::ToGlibPtr, WebViewExt};

                    extern "C" {
                        fn webkit_settings_get_all_features() -> *mut c_void;
                        fn webkit_feature_list_find(
                            feature_list: *mut c_void,
                            identifier: *const c_char,
                        ) -> *mut c_void;
                        fn webkit_feature_list_unref(feature_list: *mut c_void);
                        fn webkit_settings_set_feature_enabled(
                            settings: *mut c_void,
                            feature: *mut c_void,
                            enabled: i32,
                        );
                    }

                    if let Some(settings) = webview.inner().settings() {
                        unsafe {
                            let list = webkit_settings_get_all_features();
                            if !list.is_null() {
                                let feature = [
                                    c"PreferPageRenderingUpdatesNear60FPSEnabled".as_ptr(),
                                    c"PreferPageRenderingUpdatesNear60FPS".as_ptr(),
                                ]
                                .into_iter()
                                .map(|id| webkit_feature_list_find(list, id))
                                .find(|p| !p.is_null());

                                if let Some(feat) = feature {
                                    let settings_ptr = ToGlibPtr::<
                                        *mut webkit2gtk::ffi::WebKitSettings,
                                    >::to_glib_none(&settings)
                                    .0 as *mut c_void;
                                    webkit_settings_set_feature_enabled(settings_ptr, feat, 0);
                                }
                                webkit_feature_list_unref(list);
                            }
                        }
                    }
                });
            }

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
            commands::autocomplete_tags,
            commands::autocomplete_tags_smart,
            commands::save_tag_alias,
            commands::expand_query_aliases,
            commands::get_recommended_illusts,
            commands::get_ranking_illusts,
            commands::get_user_bookmarks,
            commands::get_illust_detail,
            commands::get_related_illusts,
            commands::set_bookmark,
            commands::get_illust_comments,
            commands::build_server_query,
            commands::filter_artworks_local,
            commands::filter_artwork_ids_local,
            commands::list_query_presets,
            commands::save_query_preset,
            commands::delete_query_preset,
            commands::prefetch_post_window,
            commands::cancel_post_prefetch,
            commands::get_post_cache_status,
            commands::set_prefetch_concurrency,
            commands::get_prefetch_concurrency,
            commands::prefetch_low_priority,
            commands::prefetch_hover,
            commands::cancel_hover_prefetch,
            commands::warm_l1_thumbnails,
            commands::run_cache_eviction,
            commands::get_l2_max_bytes,
            commands::set_l2_max_bytes,
            commands::download_original_pages,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

fn handle_deep_link_url(app: tauri::AppHandle, url: String) {
    info!("Received deep-link callback: pixiv://...");
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        match state.pixiv.auth.complete_pkce_login(&url).await {
            Ok(status) => {
                let _ = app.emit("auth-updated", status);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_focus();
                }
            }
            Err(e) => {
                warn!("Deep-link PKCE completion failed: {}", e);
                let _ = app.emit("auth-error", e.to_string());
            }
        }
    });
}
