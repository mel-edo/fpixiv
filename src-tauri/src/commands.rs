use tauri::State;

use crate::models::{
    Artwork, AuthStatus, CacheKey, PageUrls, PaginatedArtworks, PaginatedComments, SearchParams,
    SizeTier, Tag,
};
use crate::query::{
    evaluate_artwork, evaluate_meta_item, extract_server_terms, parse_query, ArtworkFilterMeta,
    LocalFilters, QueryPreset,
};
use crate::AppState;

#[derive(serde::Serialize)]
pub struct CacheStats {
    pub l1_entries: u64,
    pub l1_bytes: u64,
    pub l2_bytes: u64,
}

#[tauri::command]
pub fn get_cache_stats(state: State<'_, AppState>) -> Result<CacheStats, String> {
    let l1_entries = state.proxy.cache.l1.entry_count();
    let l1_bytes = state.proxy.cache.l1.weighted_size();
    let l2_bytes = state
        .proxy
        .cache
        .l2
        .total_bytes()
        .map_err(|e| e.to_string())?;

    Ok(CacheStats {
        l1_entries,
        l1_bytes,
        l2_bytes,
    })
}

#[tauri::command]
pub async fn save_credentials(
    state: State<'_, AppState>,
    refresh_token: Option<String>,
    phpsessid: Option<String>,
) -> Result<AuthStatus, String> {
    state
        .pixiv
        .auth
        .save_credentials(refresh_token, phpsessid)
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.pixiv.auth.status().await)
}

#[tauri::command]
pub async fn get_auth_status(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    Ok(state.pixiv.auth.status().await)
}

#[tauri::command]
pub async fn clear_credentials(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    state
        .pixiv
        .auth
        .clear_credentials()
        .await
        .map_err(|e| e.to_string())?;
    Ok(state.pixiv.auth.status().await)
}

#[tauri::command]
pub async fn test_connection(state: State<'_, AppState>) -> Result<AuthStatus, String> {
    state
        .pixiv
        .test_connection()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn start_browser_pkce_login(state: State<'_, AppState>) -> Result<String, String> {
    let url = state.pixiv.auth.start_pkce_login().await;
    open_in_system_browser(&url)?;
    Ok(url)
}

#[tauri::command]
pub async fn complete_browser_pkce_login(
    state: State<'_, AppState>,
    code_or_url: String,
) -> Result<AuthStatus, String> {
    state
        .pixiv
        .auth
        .complete_pkce_login(&code_or_url)
        .await
        .map_err(|e| e.to_string())
}

fn open_in_system_browser(url: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let status = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();

    status
        .map(|_| ())
        .map_err(|e| format!("Failed to open system browser: {e}"))
}

#[tauri::command]
pub async fn search_illusts(
    state: State<'_, AppState>,
    params: SearchParams,
) -> Result<PaginatedArtworks, String> {
    state
        .pixiv
        .search_illusts(params)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn autocomplete_tags(
    state: State<'_, AppState>,
    word: String,
) -> Result<Vec<Tag>, String> {
    state
        .pixiv
        .autocomplete_tags(&word)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_recommended_illusts(
    state: State<'_, AppState>,
    offset: Option<String>,
) -> Result<PaginatedArtworks, String> {
    state
        .pixiv
        .get_recommended_illusts(offset)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_ranking_illusts(
    state: State<'_, AppState>,
    mode: String,
    offset: Option<String>,
) -> Result<PaginatedArtworks, String> {
    state
        .pixiv
        .get_ranking_illusts(&mode, offset)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_user_bookmarks(
    state: State<'_, AppState>,
    restrict: Option<String>,
    max_bookmark_id: Option<String>,
) -> Result<PaginatedArtworks, String> {
    state
        .pixiv
        .get_user_bookmarks(restrict.as_deref().unwrap_or("public"), max_bookmark_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_illust_detail(
    state: State<'_, AppState>,
    illust_id: u64,
) -> Result<Artwork, String> {
    state
        .pixiv
        .get_illust_detail(illust_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_related_illusts(
    state: State<'_, AppState>,
    illust_id: u64,
    offset: Option<String>,
) -> Result<PaginatedArtworks, String> {
    state
        .pixiv
        .get_related_illusts(illust_id, offset)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_bookmark(
    state: State<'_, AppState>,
    illust_id: u64,
    bookmarked: bool,
) -> Result<(), String> {
    state
        .pixiv
        .set_bookmark(illust_id, bookmarked)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_illust_comments(
    state: State<'_, AppState>,
    illust_id: u64,
    offset: Option<String>,
) -> Result<PaginatedComments, String> {
    state
        .pixiv
        .get_illust_comments(illust_id, offset)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn build_server_query(query_text: String) -> Result<String, String> {
    let ast = parse_query(&query_text).map_err(|e| e.to_string())?;
    Ok(extract_server_terms(&ast))
}

#[tauri::command]
pub fn filter_artworks_local(
    artworks: Vec<Artwork>,
    query_text: String,
    filters: LocalFilters,
) -> Result<Vec<Artwork>, String> {
    let ast = parse_query(&query_text).map_err(|e| e.to_string())?;
    Ok(artworks
        .into_iter()
        .filter(|art| evaluate_artwork(&ast, art, &filters))
        .collect())
}

#[tauri::command]
pub fn filter_artwork_ids_local(
    items: Vec<ArtworkFilterMeta>,
    query_text: String,
    filters: LocalFilters,
) -> Result<Vec<u64>, String> {
    let ast = parse_query(&query_text).map_err(|e| e.to_string())?;
    Ok(items
        .into_iter()
        .filter(|meta| evaluate_meta_item(&ast, meta, &filters))
        .map(|meta| meta.id)
        .collect())
}

#[tauri::command]
pub fn list_query_presets(state: State<'_, AppState>) -> Result<Vec<QueryPreset>, String> {
    state.presets.list().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_query_preset(
    state: State<'_, AppState>,
    name: String,
    query_text: String,
) -> Result<QueryPreset, String> {
    state
        .presets
        .save(&name, &query_text)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_query_preset(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    state.presets.delete(id).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn prefetch_post_window(
    state: State<'_, AppState>,
    illust_id: u64,
    pages: Vec<PageUrls>,
    current_page: u32,
    tier: SizeTier,
) {
    state
        .prefetcher
        .prefetch_post_window(illust_id, &pages, current_page, tier);
}

#[tauri::command]
pub fn cancel_post_prefetch(state: State<'_, AppState>) {
    state.prefetcher.cancel_post_prefetch();
}

#[tauri::command]
pub async fn get_post_cache_status(
    state: State<'_, AppState>,
    illust_id: u64,
    page_count: u32,
    tier: SizeTier,
) -> Result<Vec<bool>, String> {
    Ok(state
        .prefetcher
        .get_post_cache_status(illust_id, page_count, tier)
        .await)
}

#[tauri::command]
pub fn set_prefetch_concurrency(state: State<'_, AppState>, concurrency: usize) {
    state.prefetcher.set_concurrency(concurrency);
}

#[tauri::command]
pub fn get_prefetch_concurrency(state: State<'_, AppState>) -> usize {
    state.prefetcher.get_concurrency()
}

#[derive(serde::Deserialize)]
pub struct LowPriorityItem {
    pub illust_id: u64,
    pub page_index: u32,
    pub tier: SizeTier,
    pub url: String,
}

#[tauri::command]
pub fn prefetch_low_priority(state: State<'_, AppState>, items: Vec<LowPriorityItem>) {
    let mapped = items
        .into_iter()
        .map(|it| (CacheKey::new(it.illust_id, it.page_index, it.tier), it.url))
        .collect();
    state.prefetcher.enqueue_low_priority(mapped);
}

#[tauri::command]
pub fn prefetch_hover(state: State<'_, AppState>, items: Vec<LowPriorityItem>) {
    let mapped = items
        .into_iter()
        .map(|it| (CacheKey::new(it.illust_id, it.page_index, it.tier), it.url))
        .collect();
    state.prefetcher.enqueue_hover_prefetch(mapped);
}

#[tauri::command]
pub fn cancel_hover_prefetch(state: State<'_, AppState>) {
    state.prefetcher.cancel_hover_prefetch();
}

#[tauri::command]
pub async fn warm_l1_thumbnails(
    state: State<'_, AppState>,
    items: Vec<LowPriorityItem>,
) -> Result<(), String> {
    let mut missing = Vec::new();
    for it in items {
        let key = CacheKey::new(it.illust_id, it.page_index, it.tier);
        // `cache.get` checks L1 and promotes L2 hits into L1 automatically.
        match state.proxy.cache.get(&key).await {
            Ok(Some(_)) => {}
            _ => missing.push((key, it.url)),
        }
    }
    if !missing.is_empty() {
        state.prefetcher.enqueue_low_priority(missing);
    }
    Ok(())
}

#[tauri::command]
pub async fn run_cache_eviction(state: State<'_, AppState>) -> Result<usize, String> {
    state.proxy.cache.l1.invalidate_all();
    state
        .proxy
        .cache
        .l2
        .evict_if_needed()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_l2_max_bytes(state: State<'_, AppState>) -> u64 {
    state.proxy.cache.l2.max_bytes()
}

#[tauri::command]
pub async fn set_l2_max_bytes(
    state: State<'_, AppState>,
    max_bytes: u64,
) -> Result<usize, String> {
    state.proxy.cache.l2.set_max_bytes(max_bytes);
    state
        .proxy
        .cache
        .l2
        .evict_if_needed()
        .await
        .map_err(|e| e.to_string())
}
