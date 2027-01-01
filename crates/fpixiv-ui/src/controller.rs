use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use fpixiv_core::download::{download_original_pages, DownloadPageSpec};
use fpixiv_core::models::{Artwork, CacheKey, SearchParams, SearchTarget, SizeTier};
use fpixiv_core::query::{parse_query, QueryNode};
use fpixiv_core::CoreContext;
use tokio::sync::mpsc;

use crate::state::{
    AppEvent, CachedFeed, CommentsState, FeedMode, RecentSearch, RelatedState, UiState,
};

pub struct Controller {
    pub core: Arc<CoreContext>,
    pub runtime: tokio::runtime::Handle,
    pub tx: mpsc::UnboundedSender<AppEvent>,
}

impl Controller {
    pub fn new(
        core: Arc<CoreContext>,
        runtime: tokio::runtime::Handle,
        tx: mpsc::UnboundedSender<AppEvent>,
    ) -> Self {
        Self { core, runtime, tx }
    }

    pub fn load_persisted_state(&self, state: &mut UiState) {
        state.presets = self.core.presets.list().unwrap_or_default();
        state.history_entries = self.core.presets.list_view_history(1000).unwrap_or_default();
        state.prefetch_concurrency = self.core.prefetcher.get_concurrency();
        state.l2_max_gib = (self.core.proxy.cache.l2.max_bytes() / (1024 * 1024 * 1024)).max(1);

        if let Ok(Some(raw)) = self.core.presets.get_setting("local_filters") {
            if let Ok(f) = serde_json::from_str(&raw) {
                state.local_filters = f;
            }
        }
        if let Ok(Some(raw)) = self.core.presets.get_setting("blacklisted_tags") {
            if let Ok(tags) = serde_json::from_str::<Vec<String>>(&raw) {
                state.blacklisted_tags = tags;
            }
        }
        if let Ok(Some(raw)) = self.core.presets.get_setting("recent_searches") {
            if let Ok(recents) = serde_json::from_str::<Vec<RecentSearch>>(&raw) {
                state.recent_searches = recents;
            }
        }
        if let Ok(Some(raw)) = self.core.presets.get_setting("ui_zoom") {
            if let Ok(z) = raw.parse::<f32>() {
                state.ui_zoom = z.clamp(75.0, 150.0);
            }
        }

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let status = core.pixiv.auth.status().await;
            let _ = tx.send(AppEvent::AuthUpdated(status));
        });
    }

    pub fn save_local_filters(&self, state: &UiState) {
        if let Ok(json) = serde_json::to_string(&state.local_filters) {
            let _ = self.core.presets.set_setting("local_filters", &json);
        }
    }

    pub fn save_blacklist(&self, state: &UiState) {
        if let Ok(json) = serde_json::to_string(&state.blacklisted_tags) {
            let _ = self.core.presets.set_setting("blacklisted_tags", &json);
        }
    }

    pub fn save_recent_searches(&self, state: &UiState) {
        if let Ok(json) = serde_json::to_string(&state.recent_searches) {
            let _ = self.core.presets.set_setting("recent_searches", &json);
        }
    }

    pub fn save_ui_zoom(&self, zoom: f32) {
        let _ = self
            .core
            .presets
            .set_setting("ui_zoom", &(zoom as i32).to_string());
    }

    fn active_account_key(&self, state: &UiState) -> String {
        if let Some(uid) = state.auth_status.user_id {
            let s = uid.to_string();
            let _ = self.core.presets.set_setting("last_user_id", &s);
            return s;
        }
        self.core
            .presets
            .get_setting("last_user_id")
            .ok()
            .flatten()
            .unwrap_or_else(|| "default".to_owned())
    }

    fn load_persisted_home(&self, state: &UiState) -> Option<CachedFeed> {
        let key = format!("last_feed_{}", self.active_account_key(state));
        let raw = self.core.presets.get_setting(&key).ok().flatten()?;
        let parsed: CachedFeed = serde_json::from_str(&raw).ok()?;
        if parsed.items.is_empty() {
            None
        } else {
            Some(parsed)
        }
    }

    fn save_persisted_home(&self, state: &UiState, items: &[Artwork], next_offset: Option<String>) {
        let key = format!("last_feed_{}", self.active_account_key(state));
        let compact = CachedFeed {
            items: items.iter().take(60).cloned().collect(),
            next_offset,
        };
        if let Ok(json) = serde_json::to_string(&compact) {
            let _ = self.core.presets.set_setting(&key, &json);
        }
    }

    pub fn warm_top_thumbnails(&self, items: &[Artwork]) {
        let batch: Vec<(CacheKey, String)> = items
            .iter()
            .take(16)
            .filter_map(|art| {
                let p0 = art.pages.first()?;
                let url = if !p0.medium.is_empty() {
                    &p0.medium
                } else {
                    &p0.square_medium
                };
                if url.is_empty() {
                    None
                } else {
                    Some((
                        CacheKey::new(art.id, 0, SizeTier::Medium),
                        url.clone(),
                    ))
                }
            })
            .collect();
        if !batch.is_empty() {
            self.core.prefetcher.enqueue_low_priority(batch);
        }
    }

    pub fn load_feed(
        &self,
        state: &mut UiState,
        mode: Option<FeedMode>,
        force_refresh: bool,
        explicit_submit: bool,
    ) {
        state.active_feed_req_id = state.active_feed_req_id.wrapping_add(1);
        state.feed_scroll_seq = state.feed_scroll_seq.wrapping_add(1);
        let req_id = state.active_feed_req_id;
        let target_mode = mode.unwrap_or(state.feed_mode);
        state.feed_mode = target_mode;
        state.feed_error = None;

        if target_mode == FeedMode::History {
            if !state.auth_status.has_refresh_token && !state.auth_status.is_authenticated {
                state.raw_artworks.clear();
                state.filtered_artworks.clear();
                state.next_offset = None;
                state.feed_loading = false;
                state.feed_loading_more = false;
                state.feed_force_refreshing = false;
                return;
            }
            state.raw_artworks = state.filtered_history();
            state.next_offset = None;
            state.feed_loading = false;
            state.feed_loading_more = false;
            state.feed_force_refreshing = false;
            state.recompute_filtered();
            self.warm_top_thumbnails(&state.raw_artworks);
            return;
        }

        if force_refresh && target_mode == FeedMode::Recommended && state.pending_home_feed.is_some() {
            self.apply_pending_home_feed(state);
            return;
        }
        if force_refresh && target_mode == FeedMode::Recommended {
            state.pending_home_feed = None;
        }

        let cache_key = state.cache_key_for(target_mode);
        if !force_refresh {
            if let Some(cached) = state.feed_cache.get(&cache_key).cloned() {
                if !cached.items.is_empty() {
                    state.raw_artworks = cached.items;
                    state.next_offset = cached.next_offset;
                    state.feed_loading = false;
                    state.feed_loading_more = false;
                    state.feed_force_refreshing = false;
                    state.recompute_filtered();
                    self.warm_top_thumbnails(&state.raw_artworks);
                    return;
                }
            }

            if target_mode == FeedMode::Recommended {
                if let Some(persisted) = self.load_persisted_home(state) {
                    state.raw_artworks = persisted.items.clone();
                    state.next_offset = persisted.next_offset.clone();
                    state.set_cached_feed(cache_key.clone(), persisted);
                    state.initial_images_ready = true;
                    state.feed_loading = false;
                    state.feed_loading_more = false;
                    state.feed_force_refreshing = false;
                    state.recompute_filtered();
                    self.warm_top_thumbnails(&state.raw_artworks);

                    // Background refresh guarded by req_id
                    let core = Arc::clone(&self.core);
                    let tx = self.tx.clone();
                    self.runtime.spawn(async move {
                        let res = core
                            .pixiv
                            .get_recommended_illusts(None)
                            .await
                            .map_err(|e| e.to_string());
                        let _ = tx.send(AppEvent::BgHomeRefreshed {
                            req_id,
                            result: res,
                        });
                    });
                    return;
                }
            }
        }

        if target_mode == FeedMode::Search && !explicit_submit {
            if let Err(err) = parse_query(&state.query_text) {
                let _ = err;
                return;
            }
        }

        state.auto_paginate_count = 0;
        state.feed_loading = true;
        state.feed_loading_more = false;
        state.feed_force_refreshing = force_refresh;
        state.feed_load_started = Some(Instant::now());
        state.feed_loader_progress = 0.10;
        if force_refresh {
            state.raw_artworks.clear();
            state.filtered_artworks.clear();
            state.next_offset = None;
        }

        self.spawn_fetch_page(state, req_id, target_mode, cache_key, None, explicit_submit, false);
    }

    pub fn load_more_feed(&self, state: &mut UiState) {
        let Some(offset) = state.next_offset.clone() else {
            return;
        };
        if state.feed_loading || state.feed_loading_more || state.feed_mode == FeedMode::History {
            return;
        }
        state.feed_loading_more = true;
        let req_id = state.active_feed_req_id;
        let mode = state.feed_mode;
        let cache_key = state.cache_key_for(mode);
        self.spawn_fetch_page(state, req_id, mode, cache_key, Some(offset), false, true);
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_fetch_page(
        &self,
        state: &UiState,
        req_id: u64,
        mode: FeedMode,
        cache_key: String,
        offset: Option<String>,
        explicit_submit: bool,
        is_more: bool,
    ) {
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        let ranking_mode = state.ranking_mode;
        let bookmark_restrict = state.bookmark_restrict;
        let sort_mode = state.sort_mode;
        let query_text = state.query_text.clone();
        let exact_match = state.local_filters.exact_tag_match;

        self.runtime.spawn(async move {
            let result = match mode {
                FeedMode::Recommended => core
                    .pixiv
                    .get_recommended_illusts(offset)
                    .await
                    .map_err(|e| e.to_string()),
                FeedMode::Ranking => core
                    .pixiv
                    .get_ranking_illusts(ranking_mode.as_api_str(), offset)
                    .await
                    .map_err(|e| e.to_string()),
                FeedMode::Bookmarks => core
                    .pixiv
                    .get_user_bookmarks(bookmark_restrict.as_api_str(), offset)
                    .await
                    .map_err(|e| e.to_string()),
                FeedMode::Search => {
                    let server_word = match parse_query(&query_text) {
                        Ok(ast) => fpixiv_core::query::extract_server_terms(&ast),
                        Err(e) => {
                            let evt = if is_more {
                                AppEvent::FeedMoreLoaded {
                                    req_id,
                                    mode,
                                    cache_key,
                                    result: Err(e.to_string()),
                                }
                            } else {
                                AppEvent::FeedLoaded {
                                    req_id,
                                    mode,
                                    cache_key,
                                    result: Err(e.to_string()),
                                    explicit_submit,
                                }
                            };
                            let _ = tx.send(evt);
                            return;
                        }
                    };
                    let word = if server_word.is_empty() {
                        query_text.trim().to_owned()
                    } else {
                        server_word
                    };
                    core.pixiv
                        .search_illusts(SearchParams {
                            word,
                            search_target: Some(if exact_match {
                                SearchTarget::ExactMatchForTags
                            } else {
                                SearchTarget::PartialMatchForTags
                            }),
                            sort: Some(sort_mode),
                            offset,
                        })
                        .await
                        .map_err(|e| e.to_string())
                }
                FeedMode::History => unreachable!(),
            };

            let evt = if is_more {
                AppEvent::FeedMoreLoaded {
                    req_id,
                    mode,
                    cache_key,
                    result,
                }
            } else {
                AppEvent::FeedLoaded {
                    req_id,
                    mode,
                    cache_key,
                    result,
                    explicit_submit,
                }
            };
            let _ = tx.send(evt);
        });
    }

    pub fn apply_pending_home_feed(&self, state: &mut UiState) {
        let Some(pending) = state.pending_home_feed.take() else {
            return;
        };
        state.pending_home_shown_at = None;
        state.pending_home_fade_out_at = None;
        state.feed_mode = FeedMode::Recommended;
        state.feed_scroll_seq = state.feed_scroll_seq.wrapping_add(1);
        state.set_cached_feed("recommended".to_owned(), pending.clone());
        state.raw_artworks = pending.items;
        state.next_offset = pending.next_offset;
        state.feed_error = None;
        state.feed_loading = false;
        state.feed_loading_more = false;
        state.feed_force_refreshing = false;
        state.recompute_filtered();
        state.crossfade_alpha = 0.0;
        state.crossfade_start = Some(Instant::now());
    }

    pub fn toggle_bookmark(&self, state: &mut UiState, artwork: &Artwork) {
        let orig_bookmarked = artwork.is_bookmarked;
        let orig_count = artwork.total_bookmarks;
        let next_state = !orig_bookmarked;
        let next_count = if next_state {
            orig_count.saturating_add(1)
        } else {
            orig_count.saturating_sub(1)
        };
        let illust_id = artwork.id;

        Self::mutate_artwork_bookmark(state, illust_id, next_state, next_count);

        let restrict = if state.feed_mode == FeedMode::Bookmarks {
            state.bookmark_restrict.as_api_str().to_owned()
        } else {
            "public".to_owned()
        };

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res = core
                .pixiv
                .set_bookmark(illust_id, next_state, Some(&restrict))
                .await;
            let _ = tx.send(AppEvent::BookmarkToggled {
                illust_id,
                original_bookmarked: orig_bookmarked,
                original_count: orig_count,
                error: res.err().map(|e| e.to_string()),
            });
        });
    }

    fn mutate_artwork_bookmark(state: &mut UiState, illust_id: u64, bookmarked: bool, count: u32) {
        let update = |a: &mut Artwork| {
            if a.id == illust_id {
                a.is_bookmarked = bookmarked;
                a.total_bookmarks = count;
            }
        };
        for a in &mut state.raw_artworks {
            update(a);
        }
        for a in &mut state.filtered_artworks {
            update(a);
        }
        for cached in state.feed_cache.values_mut() {
            for a in &mut cached.items {
                update(a);
            }
        }
        if let Some(ref mut active) = state.viewer.active_artwork {
            update(active);
        }
        if let Some(ref mut rel) = state.viewer.related {
            for a in &mut rel.items {
                update(a);
            }
        }
        for a in &mut state.viewer.queue {
            update(a);
        }
    }

    pub fn open_artwork(
        &self,
        state: &mut UiState,
        artwork: Artwork,
        page: usize,
        push_history: bool,
        source_rect: Option<egui::Rect>,
    ) {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        state.history_entries.retain(|e| e.artwork.id != artwork.id);
        state.history_entries.insert(
            0,
            fpixiv_core::query::presets::HistoryEntry {
                artwork: artwork.clone(),
                viewed_at: now_ms,
            },
        );
        state.history_entries.truncate(1000);
        let core = Arc::clone(&self.core);
        let art_for_hist = artwork.clone();
        self.runtime.spawn(async move {
            let _ = core.presets.record_view_history(&art_for_hist, now_ms);
        });

        if push_history {
            if let Some(prev) = state.viewer.active_artwork.take() {
                if prev.id != artwork.id {
                    state.viewer.history_stack.push(prev);
                }
            }
        } else {
            state.viewer.history_stack.clear();
        }

        let illust_id = artwork.id;
        let is_ugoira = artwork.is_ugoira;
        state.viewer.queue.retain(|a| a.id != illust_id);
        state.viewer.open_seq = state.viewer.open_seq.wrapping_add(1);
        state.viewer.closing_start = None;
        state.viewer.open_source_rect = source_rect;
        state.viewer.open_anim_start = source_rect.map(|_| Instant::now());
        state.viewer.current_page = page;
        state.viewer.quality = SizeTier::Large;
        state.viewer.show_comments = false;
        state.viewer.scale = 1.0;
        state.viewer.pan = egui::Vec2::ZERO;
        state.viewer.last_prefetch_sig = None;
        state.viewer.last_hscroll_page = None;
        state.viewer.hscroll_offset = 0.0;
        state.viewer.ugoira = None;
        state.viewer.ugoira_loading = false;
        state.viewer.active_artwork = Some(artwork);
        state.viewer.comments = Some(CommentsState::new(illust_id));
        state.viewer.related = Some(RelatedState::new(illust_id));

        self.load_related(state, illust_id, None, false);
        if is_ugoira {
            self.load_ugoira(state, illust_id);
        }
    }

    pub fn close_viewer(&self, state: &mut UiState) {
        if state.viewer.active_artwork.is_none() {
            return;
        }
        self.core.prefetcher.cancel_post_prefetch();
        if state.viewer.closing_start.is_some() {
            self.finish_close_viewer(state);
        } else {
            state.viewer.closing_start = Some(Instant::now());
        }
    }

    pub fn finish_close_viewer(&self, state: &mut UiState) {
        state.viewer.closing_start = None;
        state.viewer.current_page = 0;
        state.viewer.active_artwork = None;
        state.viewer.open_source_rect = None;
        state.viewer.open_anim_start = None;
        state.viewer.history_stack.clear();
        state.viewer.show_comments = false;
        state.viewer.ugoira = None;
        state.viewer.ugoira_loading = false;
        state.viewer.last_prefetch_sig = None;
        state.viewer.related = None;
        state.viewer.comments = None;
    }

    pub fn go_back_artwork(&self, state: &mut UiState) -> bool {
        let Some(prev) = state.viewer.history_stack.pop() else {
            return false;
        };
        let illust_id = prev.id;
        state.viewer.open_seq = state.viewer.open_seq.wrapping_add(1);
        state.viewer.open_source_rect = None;
        state.viewer.open_anim_start = None;
        state.viewer.current_page = 0;
        state.viewer.quality = SizeTier::Large;
        state.viewer.show_comments = false;
        state.viewer.scale = 1.0;
        state.viewer.pan = egui::Vec2::ZERO;
        state.viewer.last_prefetch_sig = None;
        state.viewer.active_artwork = Some(prev);
        state.viewer.comments = Some(CommentsState::new(illust_id));
        state.viewer.related = Some(RelatedState::new(illust_id));
        self.load_related(state, illust_id, None, false);
        true
    }

    pub fn enqueue_artwork(&self, state: &mut UiState, artwork: Artwork) {
        if state.viewer.queue.iter().any(|a| a.id == artwork.id) {
            return;
        }
        if let Some(p0) = artwork.pages.first() {
            if !p0.large.is_empty() {
                self.core.prefetcher.enqueue_low_priority(vec![(
                    CacheKey::new(artwork.id, 0, SizeTier::Large),
                    p0.large.clone(),
                )]);
            }
        }
        state.viewer.queue.push(artwork);
    }

    pub fn sync_viewer_prefetch(&self, state: &mut UiState) {
        let Some(ref art) = state.viewer.active_artwork else {
            return;
        };
        let sig = (art.id, state.viewer.current_page, state.viewer.quality);
        if state.viewer.last_prefetch_sig == Some(sig) {
            return;
        }
        state.viewer.last_prefetch_sig = Some(sig);

        self.core.prefetcher.prefetch_post_window(
            art.id,
            &art.pages,
            state.viewer.current_page as u32,
            state.viewer.quality,
        );

        if let Some(idx) = state.filtered_artworks.iter().position(|a| a.id == art.id) {
            let offsets = [1isize, 2, 3, -1];
            let mut neighbors = Vec::new();
            for off in offsets {
                let target = idx as isize + off;
                if target >= 0 && (target as usize) < state.filtered_artworks.len() {
                    let n = &state.filtered_artworks[target as usize];
                    if let Some(p0) = n.pages.first() {
                        if !p0.large.is_empty() {
                            neighbors.push((
                                CacheKey::new(n.id, 0, SizeTier::Large),
                                p0.large.clone(),
                            ));
                        }
                    }
                }
            }
            if !neighbors.is_empty() {
                self.core.prefetcher.enqueue_low_priority(neighbors);
            }
        }
    }

    pub fn load_related(
        &self,
        state: &mut UiState,
        target_id: u64,
        offset: Option<String>,
        append: bool,
    ) {
        let Some(ref mut rel) = state.viewer.related else {
            return;
        };
        rel.req_id = rel.req_id.wrapping_add(1);
        let req_id = rel.req_id;
        let illust_id = rel.illust_id;
        rel.loading = true;
        rel.error = None;

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core
                .pixiv
                .get_related_illusts(target_id, offset)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::RelatedLoaded {
                illust_id,
                req_id,
                append,
                result,
            });
        });
    }

    pub fn load_comments(&self, state: &mut UiState, append: bool) {
        let Some(ref mut comments) = state.viewer.comments else {
            return;
        };
        if comments.loading {
            return;
        }
        let offset = if append {
            comments.next_offset.clone()
        } else {
            None
        };
        if append && offset.is_none() {
            return;
        }
        comments.loading = true;
        comments.error = None;
        let illust_id = comments.illust_id;

        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let result = core
                .pixiv
                .get_illust_comments(illust_id, offset)
                .await
                .map_err(|e| e.to_string());
            let _ = tx.send(AppEvent::CommentsLoaded {
                illust_id,
                append,
                result,
            });
        });
    }

    pub fn download_pages(&self, state: &mut UiState, all_pages: bool) {
        if state.viewer.saving_mode.is_some() {
            return;
        }
        let Some(ref art) = state.viewer.active_artwork else {
            return;
        };
        let pages: Vec<DownloadPageSpec> = if all_pages {
            art.pages
                .iter()
                .enumerate()
                .map(|(i, p)| DownloadPageSpec {
                    page_index: i as u32,
                    original_url: if !p.original.is_empty() {
                        p.original.clone()
                    } else {
                        p.large.clone()
                    },
                })
                .collect()
        } else {
            let idx = state.viewer.current_page.min(art.pages.len().saturating_sub(1));
            art.pages
                .get(idx)
                .map(|p| {
                    vec![DownloadPageSpec {
                        page_index: idx as u32,
                        original_url: if !p.original.is_empty() {
                            p.original.clone()
                        } else {
                            p.large.clone()
                        },
                    }]
                })
                .unwrap_or_default()
        };

        state.viewer.saving_mode = Some(if all_pages { "all" } else { "single" });
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        let illust_id = art.id;
        let user_id = art.user_id;
        let user_name = art.user_name.clone();
        self.runtime.spawn(async move {
            let res = download_original_pages(
                &core.proxy,
                &core.downloads_dir,
                illust_id,
                user_id,
                &user_name,
                pages,
            )
            .await;
            let _ = tx.send(AppEvent::DownloadFinished(res));
        });
    }

    pub fn download_artwork_original(&self, art: &Artwork) {
        let Some(p) = art.pages.first() else {
            return;
        };
        let pages = vec![DownloadPageSpec {
            page_index: 0,
            original_url: if !p.original.is_empty() {
                p.original.clone()
            } else {
                p.large.clone()
            },
        }];
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        let illust_id = art.id;
        let user_id = art.user_id;
        let user_name = art.user_name.clone();
        self.runtime.spawn(async move {
            let res = download_original_pages(
                &core.proxy,
                &core.downloads_dir,
                illust_id,
                user_id,
                &user_name,
                pages,
            )
            .await;
            let _ = tx.send(AppEvent::DownloadFinished(res));
        });
    }

    pub fn trigger_autocomplete(&self, state: &mut UiState, word: &str, is_blacklist: bool) {
        let trimmed = word.trim().to_owned();
        if trimmed.is_empty() || (trimmed.is_ascii() && trimmed.len() < 2) {
            if is_blacklist {
                state.bl_suggestions.clear();
                state.bl_related.clear();
                state.bl_open = false;
            } else {
                state.ac_alias = None;
                state.ac_suggestions.clear();
                state.ac_related.clear();
                state.ac_open = false;
            }
            return;
        }

        let run_id = if is_blacklist {
            state.bl_ac_run_id = state.bl_ac_run_id.wrapping_add(1);
            state.bl_ac_run_id
        } else {
            state.ac_run_id = state.ac_run_id.wrapping_add(1);
            state.ac_run_id
        };

        let alias: Option<String> = None;
        let lower_q = trimmed.to_ascii_lowercase();
        let local_matches: Vec<fpixiv_core::models::Tag> = state
            .tag_translations
            .iter()
            .filter(|(_, tr)| tr.to_ascii_lowercase().starts_with(&lower_q))
            .take(3)
            .map(|(jp, tr)| fpixiv_core::models::Tag {
                name: jp.clone(),
                translated_name: Some(tr.clone()),
            })
            .collect();
        let is_ascii = trimmed.is_ascii();
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();

        self.runtime.spawn(async move {
            let (ac_res, related) = tokio::join!(
                core.pixiv.autocomplete_tags(&trimmed),
                async {
                    if is_ascii {
                        core.pixiv.fetch_related_search_tags(&trimmed).await
                    } else {
                        Vec::new()
                    }
                }
            );
            let mut autocomplete = ac_res.unwrap_or_default();
            for lm in local_matches {
                if !autocomplete.iter().any(|t| t.name == lm.name) {
                    autocomplete.insert(0, lm);
                }
            }
            // Fill any missing translated_name on autocomplete tags from related tag translations
            for tag in &mut autocomplete {
                if tag.translated_name.is_none() {
                    if let Some(tr) = related
                        .iter()
                        .find(|r| r.name.eq_ignore_ascii_case(&tag.name))
                        .and_then(|r| r.translated_name.clone())
                    {
                        tag.translated_name = Some(tr);
                    }
                }
            }
            if is_blacklist {
                let _ = tx.send(AppEvent::BlacklistAutocompleteLoaded {
                    run_id,
                    autocomplete,
                    related,
                });
            } else {
                let _ = tx.send(AppEvent::AutocompleteLoaded {
                    run_id,
                    alias,
                    autocomplete,
                    related,
                });
            }
        });
    }

    pub fn start_pkce_login(&self) {
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let url = core.pixiv.auth.start_pkce_login().await;
            let _ = open_in_system_browser(&url);
            let _ = tx.send(AppEvent::PkceUrlReady(url));
        });
    }

    pub fn complete_pkce_login(&self, state: &mut UiState, code_or_url: String) {
        state.auth_loading = true;
        state.auth_error = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.pixiv.auth.complete_pkce_login(&code_or_url).await {
                Ok(status) => {
                    let _ = tx.send(AppEvent::AuthUpdated(status));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::AuthError(e.to_string()));
                }
            }
        });
    }

    pub fn expand_query_aliases(&self, query_text: &str) -> String {
        let mut out = Vec::new();
        for part in query_text.split_whitespace() {
            let upper = part.to_ascii_uppercase();
            if upper == "AND" || upper == "OR" || upper == "NOT" {
                out.push(part.to_owned());
                continue;
            }
            let clean = part.trim_matches(|c| c == '(' || c == ')' || c == '"');
            if !clean.is_empty() && !clean.starts_with('-') {
                if let Ok(Some(jp)) = self.core.presets.lookup_alias(clean) {
                    if part == clean {
                        out.push(format!("({clean} OR {jp})"));
                        continue;
                    }
                }
            }
            out.push(part.to_owned());
        }
        out.join(" ")
    }

    pub fn save_credentials(
        &self,
        state: &mut UiState,
        refresh_token: Option<String>,
        phpsessid: Option<String>,
    ) {
        state.auth_loading = true;
        state.auth_error = None;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.pixiv.auth.save_credentials(refresh_token, phpsessid).await {
                Ok(()) => {
                    let status = match core.pixiv.test_connection().await {
                        Ok(s) => s,
                        Err(_) => core.pixiv.auth.status().await,
                    };
                    let _ = tx.send(AppEvent::AuthUpdated(status));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::AuthError(e.to_string()));
                }
            }
        });
    }

    pub fn clear_credentials(&self, state: &mut UiState) {
        state.auth_loading = true;
        state.auth_error = None;
        let account_key = format!("last_feed_{}", self.active_account_key(state));
        let _ = self.core.presets.set_setting(&account_key, "");
        state.feed_cache.clear();
        state.feed_cache_order.clear();
        state.raw_artworks.clear();
        state.filtered_artworks.clear();
        state.next_offset = None;
        state.pending_home_feed = None;
        state.feed_error = None;
        state.feed_loading = false;
        state.feed_loading_more = false;
        state.feed_force_refreshing = false;
        state.feed_mode = FeedMode::Recommended;
        state.auth_status.has_refresh_token = false;
        state.auth_status.has_phpsessid = false;
        state.auth_status.is_authenticated = false;
        state.auth_status.user_id = None;
        state.auth_status.user_name = None;
        state.auth_open = false;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            match core.pixiv.auth.clear_credentials().await {
                Ok(()) => {
                    let status = core.pixiv.auth.status().await;
                    let _ = tx.send(AppEvent::AuthUpdated(status));
                }
                Err(e) => {
                    let _ = tx.send(AppEvent::AuthError(e.to_string()));
                }
            }
        });
    }

    pub fn load_ugoira(&self, state: &mut UiState, illust_id: u64) {
        state.viewer.ugoira_loading = true;
        let core = Arc::clone(&self.core);
        let tx = self.tx.clone();
        self.runtime.spawn(async move {
            let res: Result<Vec<(egui::ColorImage, u64)>, String> = async {
                let meta = core
                    .pixiv
                    .get_ugoira_metadata(illust_id)
                    .await
                    .map_err(|e| e.to_string())?;
                let zip_bytes = core
                    .pixiv
                    .fetch_ugoira_zip(&meta.zip_url)
                    .await
                    .map_err(|e| e.to_string())?;

                tokio::task::spawn_blocking(move || {
                    use std::io::Read;
                    let cursor = std::io::Cursor::new(zip_bytes);
                    let mut archive =
                        zip::ZipArchive::new(cursor).map_err(|e| e.to_string())?;
                    let mut out = Vec::with_capacity(meta.frames.len());
                    for frame in &meta.frames {
                        let mut file = archive
                            .by_name(&frame.file)
                            .map_err(|e| e.to_string())?;
                        let mut buf = Vec::new();
                        file.read_to_end(&mut buf).map_err(|e| e.to_string())?;
                        let dyn_img =
                            image::load_from_memory(&buf).map_err(|e| e.to_string())?;
                        let rgba = dyn_img.to_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        let color_img =
                            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                        out.push((color_img, frame.delay));
                    }
                    Ok(out)
                })
                .await
                .map_err(|e| e.to_string())?
            }
            .await;

            let _ = tx.send(AppEvent::UgoiraLoaded {
                illust_id,
                result: res,
            });
        });
    }

    pub fn process_events(
        &self,
        ctx: &egui::Context,
        state: &mut UiState,
        rx: &mut mpsc::UnboundedReceiver<AppEvent>,
    ) {
        while let Ok(evt) = rx.try_recv() {
            match evt {
                AppEvent::AuthUpdated(status) => {
                    let was_authed = state.auth_status.has_refresh_token || state.auth_status.is_authenticated;
                    state.auth_status = status.clone();
                    state.auth_loading = false;
                    state.auth_error = None;
                    if status.is_authenticated {
                        state.auth_open = false;
                    }
                    if (status.has_refresh_token || status.is_authenticated)
                        && (!was_authed || (state.raw_artworks.is_empty() && !state.feed_loading))
                    {
                        let mode = if state.feed_mode == FeedMode::History {
                            FeedMode::History
                        } else {
                            FeedMode::Recommended
                        };
                        self.load_feed(state, Some(mode), false, false);
                    }
                }
                AppEvent::AuthError(err) => {
                    state.auth_loading = false;
                    state.auth_error = Some(err.clone());
                    state.query_error = Some((err, Instant::now()));
                }
                AppEvent::PkceUrlReady(url) => {
                    state.pkce_url_opened = Some(url);
                }
                AppEvent::FeedLoaded {
                    req_id,
                    mode,
                    cache_key,
                    result,
                    explicit_submit,
                } => {
                    if req_id != state.active_feed_req_id {
                        continue;
                    }
                    let was_force = state.feed_force_refreshing;
                    state.feed_loading = false;
                    state.feed_force_refreshing = false;
                    state.initial_images_ready = true;
                    match result {
                        Ok(page) => {
                            state.next_offset = page.next_offset.clone();
                            let entry = CachedFeed {
                                items: page.items.clone(),
                                next_offset: page.next_offset,
                            };
                            state.set_cached_feed(cache_key, entry);
                            if mode == FeedMode::Recommended && !page.items.is_empty() {
                                self.save_persisted_home(state, &page.items, state.next_offset.clone());
                            }
                            for art in &page.items {
                                for t in &art.tags {
                                    if let Some(ref tr) = t.translated_name {
                                        state.tag_translations.insert(t.name.clone(), tr.clone());
                                    }
                                }
                            }
                            state.raw_artworks = page.items;
                            state.recompute_filtered();
                            if was_force && !state.filtered_artworks.is_empty() {
                                state.feed_predecoding_until =
                                    Some(Instant::now() + std::time::Duration::from_millis(1200));
                            }
                            state.crossfade_alpha = 0.0;
                            state.crossfade_start = Some(Instant::now());
                            self.warm_top_thumbnails(&state.raw_artworks);
                        }
                        Err(msg) => {
                            let lower = msg.to_lowercase();
                            let is_syntax = mode == FeedMode::Search
                                && (lower.contains("query")
                                    || lower.contains("syntax")
                                    || lower.contains("unexpected"));
                            if is_syntax {
                                if explicit_submit {
                                    state.query_error = Some((msg, Instant::now()));
                                }
                            } else {
                                state.query_error = Some((msg, Instant::now()));
                            }
                        }
                    }
                }
                AppEvent::BgHomeRefreshed { req_id, result } => {
                    if req_id != state.active_feed_req_id || state.feed_mode != FeedMode::Recommended {
                        continue;
                    }
                    if let Ok(fresh) = result {
                        if !fresh.items.is_empty() {
                            self.save_persisted_home(state, &fresh.items, fresh.next_offset.clone());
                            let changed = fresh.items.len() != state.raw_artworks.len()
                                || fresh
                                    .items
                                    .iter()
                                    .zip(state.raw_artworks.iter())
                                    .any(|(a, b)| a.id != b.id);
                            let entry = CachedFeed {
                                items: fresh.items,
                                next_offset: fresh.next_offset,
                            };
                            if changed {
                                self.warm_top_thumbnails(&entry.items);
                                state.pending_home_feed = Some(entry);
                                state.pending_home_shown_at = Some(Instant::now());
                                state.pending_home_fade_out_at = None;
                            } else {
                                state.set_cached_feed("recommended".to_owned(), entry);
                            }
                        }
                    }
                }
                AppEvent::FeedMoreLoaded {
                    req_id,
                    mode,
                    cache_key,
                    result,
                } => {
                    if req_id != state.active_feed_req_id || mode != state.feed_mode {
                        continue;
                    }
                    state.feed_loading_more = false;
                    match result {
                        Ok(page) => {
                            let seen: HashSet<u64> = state.raw_artworks.iter().map(|a| a.id).collect();
                            let mut fresh: Vec<Artwork> = page
                                .items
                                .into_iter()
                                .filter(|a| !seen.contains(&a.id))
                                .collect();
                            if state.sort_mode == fpixiv_core::models::SearchSort::PopularDesc {
                                fresh.sort_by(|a, b| b.total_bookmarks.cmp(&a.total_bookmarks));
                            }
                            self.warm_top_thumbnails(&fresh);
                            state.raw_artworks.extend(fresh.iter().cloned());
                            state.next_offset = page.next_offset.clone();
                            state.set_cached_feed(
                                cache_key,
                                CachedFeed {
                                    items: state.raw_artworks.clone(),
                                    next_offset: page.next_offset,
                                },
                            );
                            if state.sort_mode == fpixiv_core::models::SearchSort::PopularDesc {
                                // Append newly loaded popular-sorted items below already-visible cards
                                // so scrolling never shuffles items at the top of the feed.
                                for art in fresh {
                                    if state.artwork_passes_active_filters(&art) {
                                        state.filtered_artworks.push(art);
                                    }
                                }
                            } else {
                                state.recompute_filtered();
                            }
                        }
                        Err(msg) => {
                            state.auto_paginate_count = u8::MAX;
                            state.query_error = Some((msg, Instant::now()));
                        }
                    }
                }
                AppEvent::BookmarkToggled {
                    illust_id,
                    original_bookmarked,
                    original_count,
                    error,
                } => {
                    if let Some(err) = error {
                        Self::mutate_artwork_bookmark(
                            state,
                            illust_id,
                            original_bookmarked,
                            original_count,
                        );
                        state.query_error = Some((err, Instant::now()));
                    }
                }
                AppEvent::AutocompleteLoaded {
                    run_id,
                    alias,
                    autocomplete,
                    related,
                } => {
                    if run_id == state.ac_run_id {
                        state.ac_alias = alias;
                        for t in autocomplete.iter().chain(related.iter()) {
                            if let Some(ref tr) = t.translated_name {
                                state.tag_translations.insert(t.name.clone(), tr.clone());
                            }
                        }
                        let max_ac = if state.ac_alias.is_some() { 4 } else { 5 };
                        state.ac_suggestions = autocomplete.into_iter().take(max_ac).collect();
                        let used = (if state.ac_alias.is_some() { 1 } else { 0 })
                            + state.ac_suggestions.len();
                        let rem = 7usize.saturating_sub(used);
                        state.ac_related = related.into_iter().take(rem).collect();
                        state.ac_idx = -1;
                        state.ac_open = state.ac_alias.is_some()
                            || !state.ac_suggestions.is_empty()
                            || !state.ac_related.is_empty();
                    }
                }
                AppEvent::BlacklistAutocompleteLoaded {
                    run_id,
                    autocomplete,
                    related,
                } => {
                    if run_id == state.bl_ac_run_id {
                        state.bl_suggestions = autocomplete.into_iter().take(5).collect();
                        let rem = 7usize.saturating_sub(state.bl_suggestions.len());
                        state.bl_related = related.into_iter().take(rem).collect();
                        state.bl_idx = -1;
                        state.bl_open =
                            !state.bl_suggestions.is_empty() || !state.bl_related.is_empty();
                    }
                }
                AppEvent::RelatedLoaded {
                    illust_id,
                    req_id,
                    append,
                    result,
                } => {
                    let blacklisted = state.blacklisted_tags.clone();
                    let local_filters = state.local_filters.clone();
                    let Some(ref mut rel) = state.viewer.related else {
                        continue;
                    };
                    if rel.illust_id != illust_id || rel.req_id != req_id {
                        continue;
                    }
                    rel.loading = false;
                    match result {
                        Ok(page) => {
                            let clean: Vec<Artwork> = page
                                .items
                                .into_iter()
                                .filter(|a| {
                                    a.id != illust_id
                                        && !a.tags.iter().any(|t| {
                                            let n = t.name.to_lowercase();
                                            let tr = t
                                                .translated_name
                                                .as_deref()
                                                .unwrap_or("")
                                                .to_lowercase();
                                            blacklisted
                                                .iter()
                                                .any(|b| n == *b || (!tr.is_empty() && tr == *b))
                                        })
                                        && fpixiv_core::query::evaluate_artwork(
                                            &QueryNode::MatchAll,
                                            a,
                                            &local_filters,
                                        )
                                })
                                .collect();
                            let added_count;
                            if !append {
                                self.warm_top_thumbnails(&clean);
                                added_count = clean.len();
                                rel.items = clean;
                            } else {
                                let seen: HashSet<u64> = rel.items.iter().map(|a| a.id).collect();
                                let fresh: Vec<Artwork> = clean
                                    .into_iter()
                                    .filter(|a| !seen.contains(&a.id))
                                    .collect();
                                self.warm_top_thumbnails(&fresh);
                                added_count = fresh.len();
                                rel.items.extend(fresh);
                            }
                            rel.next_offset = page.next_offset.clone();

                            if append && added_count == 0 && page.next_offset.is_none() {
                                if let Some(next_seed) = pick_next_related_seed(rel, state.viewer.active_artwork.as_ref()) {
                                    rel.used_seeds.insert(next_seed);
                                    rel.seed_illust_id = next_seed;
                                    self.load_related(state, next_seed, None, true);
                                } else {
                                    rel.exhausted = true;
                                }
                            }
                        }
                        Err(e) => {
                            rel.error = Some(e);
                        }
                    }
                }
                AppEvent::CommentsLoaded {
                    illust_id,
                    append,
                    result,
                } => {
                    let Some(ref mut comments) = state.viewer.comments else {
                        continue;
                    };
                    if comments.illust_id != illust_id {
                        continue;
                    }
                    comments.loading = false;
                    match result {
                        Ok(page) => {
                            if append {
                                comments.items.extend(page.items);
                            } else {
                                comments.items = page.items;
                            }
                            comments.next_offset = page.next_offset;
                        }
                        Err(e) => {
                            comments.error = Some(e);
                        }
                    }
                }
                AppEvent::UgoiraLoaded { illust_id, result } => {
                    if !state
                        .viewer
                        .active_artwork
                        .as_ref()
                        .is_some_and(|a| a.id == illust_id)
                    {
                        continue;
                    }
                    state.viewer.ugoira_loading = false;
                    match result {
                        Ok(frames) => {
                            let handles = frames
                                .into_iter()
                                .enumerate()
                                .map(|(i, (img, delay))| {
                                    let tex = ctx.load_texture(
                                        format!("ugoira_{illust_id}_{i}"),
                                        img,
                                        egui::TextureOptions::LINEAR,
                                    );
                                    (tex, delay)
                                })
                                .collect();
                            state.viewer.ugoira = Some(crate::state::UgoiraPlayback {
                                illust_id,
                                frames: handles,
                                current_frame: 0,
                                last_advance: Instant::now(),
                                playing: true,
                            });
                        }
                        Err(_) => {
                            state.show_toast("Failed to load Ugoira animation");
                        }
                    }
                }
                AppEvent::DownloadFinished(res) => {
                    state.viewer.saving_mode = None;
                    match res {
                        Ok(rep) => {
                            let title = if rep.saved_count > 0 {
                                if rep.saved_count == 1 {
                                    "Saved to".to_owned()
                                } else {
                                    format!("Saved {} pages to", rep.saved_count)
                                }
                            } else {
                                format!("Already exists ({}) in", rep.skipped_existing)
                            };
                            state.viewer.toast =
                                Some((title, Some(rep.folder), false, Instant::now()));
                        }
                        Err(_) => {
                            state.viewer.toast = Some((
                                "Failed to save artwork".to_owned(),
                                None,
                                true,
                                Instant::now(),
                            ));
                        }
                    }
                }
                AppEvent::CacheEvicted(res) => {
                    if let Ok(count) = res {
                        state.settings_status_msg =
                            Some(format!("L1 cleared; evicted {count} L2 entries."));
                    }
                }
            }
        }
    }
}

pub fn pick_next_related_seed(rel: &RelatedState, source: Option<&Artwork>) -> Option<u64> {
    let candidates: Vec<&Artwork> = rel
        .items
        .iter()
        .filter(|a| !rel.used_seeds.contains(&a.id))
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let src_tags: HashSet<String> = source
        .map(|s| s.tags.iter().map(|t| t.name.to_lowercase()).collect())
        .unwrap_or_default();
    let src_uid = source.map(|s| s.user_id);

    candidates
        .into_iter()
        .max_by(|a, b| {
            let score = |c: &Artwork| -> f64 {
                let mut s = 0.0;
                if !src_tags.is_empty() {
                    let overlap = c
                        .tags
                        .iter()
                        .filter(|t| src_tags.contains(&t.name.to_lowercase()))
                        .count();
                    s += overlap as f64 * 10.0;
                }
                if src_uid == Some(c.user_id) {
                    s += 8.0;
                }
                if rel.direct_related_ids.contains(&c.id) {
                    s += 4.0;
                }
                s + (c.total_bookmarks.max(10) as f64).log10().min(6.0)
            };
            score(a)
                .partial_cmp(&score(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|a| a.id)
}

fn open_in_system_browser(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    let res = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let res = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let res = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    res.map(|_| ())
}
