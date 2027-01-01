use std::path::{Path, PathBuf};
use tauri::{Manager, State};

use crate::models::{
    Artwork, AuthStatus, CacheKey, PageUrls, PaginatedArtworks, PaginatedComments, SearchParams,
    SizeTier, Tag,
};
use crate::query::presets::HistoryEntry;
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

#[derive(serde::Serialize)]
pub struct SmartTagSuggestions {
    pub alias: Option<String>,
    pub autocomplete: Vec<Tag>,
    pub related: Vec<Tag>,
}

#[tauri::command]
pub async fn autocomplete_tags_smart(
    state: State<'_, AppState>,
    word: String,
) -> Result<SmartTagSuggestions, String> {
    let trimmed = word.trim().to_owned();
    if trimmed.is_empty() {
        return Ok(SmartTagSuggestions {
            alias: None,
            autocomplete: Vec::new(),
            related: Vec::new(),
        });
    }

    let alias = state.presets.lookup_alias(&trimmed).unwrap_or(None);
    let is_ascii = trimmed.is_ascii();

    let (autocomplete_res, related) = tokio::join!(
        state.pixiv.autocomplete_tags(&trimmed),
        async {
            if alias.is_none() && is_ascii {
                state.pixiv.fetch_related_search_tags(&trimmed).await
            } else {
                Vec::new()
            }
        }
    );

    Ok(SmartTagSuggestions {
        alias,
        autocomplete: autocomplete_res.unwrap_or_default(),
        related,
    })
}

#[tauri::command]
pub fn save_tag_alias(
    state: State<'_, AppState>,
    english_term: String,
    jp_tag: String,
) -> Result<(), String> {
    state
        .presets
        .save_alias(&english_term, &jp_tag)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn expand_query_aliases(
    state: State<'_, AppState>,
    query_text: String,
) -> Result<String, String> {
    let mut out = Vec::new();
    for part in query_text.split_whitespace() {
        let upper = part.to_ascii_uppercase();
        if upper == "AND" || upper == "OR" || upper == "NOT" {
            out.push(part.to_owned());
            continue;
        }
        let clean = part.trim_matches(|c| c == '(' || c == ')' || c == '"');
        if !clean.is_empty() && !clean.starts_with('-') {
            if let Ok(Some(jp)) = state.presets.lookup_alias(clean) {
                if part == clean {
                    out.push(format!("({clean} OR {jp})"));
                    continue;
                }
            }
        }
        out.push(part.to_owned());
    }
    Ok(out.join(" "))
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
    restrict: Option<String>,
) -> Result<(), String> {
    state
        .pixiv
        .set_bookmark(illust_id, bookmarked, restrict.as_deref())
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
    let clamped = state.prefetcher.get_concurrency();
    let _ = state
        .presets
        .set_setting("prefetch_concurrency", &clamped.to_string());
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
    let _ = state
        .presets
        .set_setting("l2_max_bytes", &max_bytes.to_string());
    state
        .proxy
        .cache
        .l2
        .evict_if_needed()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_view_history(state: State<'_, AppState>) -> Result<Vec<HistoryEntry>, String> {
    state
        .presets
        .list_view_history(1000)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn record_view_history(
    state: State<'_, AppState>,
    artwork: Artwork,
    viewed_at: i64,
) -> Result<(), String> {
    state
        .presets
        .record_view_history(&artwork, viewed_at)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn clear_view_history(state: State<'_, AppState>) -> Result<(), String> {
    state.presets.clear_view_history().map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
pub struct DownloadPageSpec {
    pub page_index: u32,
    pub original_url: String,
}

#[derive(serde::Serialize)]
pub struct DownloadReport {
    pub folder: String,
    pub saved_count: usize,
    pub skipped_existing: usize,
}

#[tauri::command]
pub async fn download_original_pages(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    illust_id: u64,
    user_id: u64,
    user_name: String,
    pages: Vec<DownloadPageSpec>,
) -> Result<DownloadReport, String> {
    let downloads_root = app
        .path()
        .download_dir()
        .map_err(|e| format!("Failed to resolve Downloads directory: {e}"))?;
    let base_dir = downloads_root.join("fpixiv");
    let artist_dir = resolve_artist_folder(&base_dir, &user_name, user_id)
        .map_err(|e| format!("Failed to prepare artist folder: {e}"))?;

    let mut saved_count = 0usize;
    let mut skipped_existing = 0usize;

    for spec in pages {
        if spec.original_url.is_empty() {
            continue;
        }
        let ext = extract_ext_from_url(&spec.original_url);
        let file_name = sanitize_component(&format!("{illust_id}_p{}.{ext}", spec.page_index));
        let dest = artist_dir.join(file_name);

        if dest.exists() {
            skipped_existing += 1;
            continue;
        }

        let key = CacheKey::new(illust_id, spec.page_index, SizeTier::Original);
        let img = state
            .proxy
            .get_or_fetch(&key, &spec.original_url)
            .await
            .map_err(|e| e.to_string())?;

        // Never overwrite an existing file (`create_new(true)`).
        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .await
        {
            Ok(mut file) => {
                use tokio::io::AsyncWriteExt;
                file.write_all(&img.bytes)
                    .await
                    .map_err(|e| format!("Write failed: {e}"))?;
                saved_count += 1;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                skipped_existing += 1;
            }
            Err(e) => return Err(format!("Failed to create file: {e}")),
        }
    }

    Ok(DownloadReport {
        folder: artist_dir.to_string_lossy().into_owned(),
        saved_count,
        skipped_existing,
    })
}

fn resolve_artist_folder(base_dir: &Path, artist: &str, artist_id: u64) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(base_dir)?;
    let suffix = format!("_{artist_id}");

    // If the artist has been renamed, reuse any existing folder ending with `_{artist_id}`.
    if let Ok(entries) = std::fs::read_dir(base_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.ends_with(&suffix) {
                        return Ok(path);
                    }
                }
            }
        }
    }

    let safe_artist = sanitize_component(artist);
    let safe_artist = if safe_artist.is_empty() {
        "artist".to_owned()
    } else {
        safe_artist
    };
    let folder = base_dir.join(format!("{safe_artist}_{artist_id}"));
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn sanitize_component(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_owned()
}

fn extract_ext_from_url(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("jpg");
    let clean = sanitize_component(&ext.to_ascii_lowercase());
    if clean.is_empty() {
        "jpg".to_owned()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_artist_folder_by_id_and_sanitizes_names() {
        let dir = tempfile::TempDir::new().unwrap();
        let base = dir.path().join("fpixiv");

        let first = resolve_artist_folder(&base, "Old/Name:Test", 4242).unwrap();
        assert_eq!(first.file_name().unwrap().to_str().unwrap(), "Old_Name_Test_4242");

        // Renamed artist with same ID must reuse the existing folder
        let second = resolve_artist_folder(&base, "NewName", 4242).unwrap();
        assert_eq!(first, second);
    }
}
