use tauri::State;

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
