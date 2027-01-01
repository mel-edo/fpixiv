use std::collections::{HashMap, HashSet};
use std::time::Instant;

use fpixiv_core::download::DownloadReport;
use fpixiv_core::models::{
    Artwork, AuthStatus, Comment, PaginatedArtworks, PaginatedComments, SearchSort, SizeTier, Tag,
};
use fpixiv_core::query::evaluator::{evaluate_artwork, AspectFilter, PageFilter, SafetyFilter};
use fpixiv_core::query::presets::HistoryEntry;
use fpixiv_core::query::{parse_query, LocalFilters, QueryPreset};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedMode {
    Recommended,
    Search,
    Ranking,
    Bookmarks,
    History,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankingMode {
    Day,
    Week,
    Month,
    DayR18,
}

impl RankingMode {
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::DayR18 => "day_r18",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "Daily",
            Self::Week => "Weekly",
            Self::Month => "Monthly",
            Self::DayR18 => "Daily R-18",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BookmarkRestrict {
    Public,
    Private,
}

impl BookmarkRestrict {
    pub fn as_api_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Private => "private",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Public => "Public",
            Self::Private => "Private",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryRange {
    All,
    Day,
    Week,
    Month,
}

impl HistoryRange {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Time",
            Self::Day => "Past 24 Hours",
            Self::Week => "Past Week",
            Self::Month => "Past Month",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    Single,
    Strip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedFeed {
    pub items: Vec<Artwork>,
    pub next_offset: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentSearch {
    pub query: String,
    pub display: Option<String>,
}

#[derive(Debug, Clone)]
pub enum AppEvent {
    AuthUpdated(AuthStatus),
    AuthError(String),
    PkceUrlReady(String),
    FeedLoaded {
        req_id: u64,
        mode: FeedMode,
        cache_key: String,
        result: Result<PaginatedArtworks, String>,
        explicit_submit: bool,
    },
    BgHomeRefreshed {
        req_id: u64,
        result: Result<PaginatedArtworks, String>,
    },
    FeedMoreLoaded {
        req_id: u64,
        mode: FeedMode,
        cache_key: String,
        result: Result<PaginatedArtworks, String>,
    },
    BookmarkToggled {
        illust_id: u64,
        original_bookmarked: bool,
        original_count: u32,
        error: Option<String>,
    },
    AutocompleteLoaded {
        run_id: u64,
        alias: Option<String>,
        autocomplete: Vec<Tag>,
        related: Vec<Tag>,
    },
    BlacklistAutocompleteLoaded {
        run_id: u64,
        autocomplete: Vec<Tag>,
        related: Vec<Tag>,
    },
    RelatedLoaded {
        illust_id: u64,
        req_id: u64,
        append: bool,
        result: Result<PaginatedArtworks, String>,
    },
    CommentsLoaded {
        illust_id: u64,
        append: bool,
        result: Result<PaginatedComments, String>,
    },
    UgoiraLoaded {
        illust_id: u64,
        result: Result<Vec<(egui::ColorImage, u64)>, String>,
    },
    DownloadFinished(Result<DownloadReport, String>),
    CacheEvicted(Result<usize, String>),
}

pub struct RelatedState {
    pub illust_id: u64,
    pub items: Vec<Artwork>,
    pub next_offset: Option<String>,
    pub seed_illust_id: u64,
    pub exhausted: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub req_id: u64,
    pub used_seeds: HashSet<u64>,
    pub direct_related_ids: HashSet<u64>,
}

impl RelatedState {
    pub fn new(illust_id: u64) -> Self {
        Self {
            illust_id,
            items: Vec::new(),
            next_offset: None,
            seed_illust_id: illust_id,
            exhausted: false,
            loading: false,
            error: None,
            req_id: 0,
            used_seeds: HashSet::new(),
            direct_related_ids: HashSet::new(),
        }
    }
}

pub struct CommentsState {
    pub illust_id: u64,
    pub items: Vec<Comment>,
    pub next_offset: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
}

impl CommentsState {
    pub fn new(illust_id: u64) -> Self {
        Self {
            illust_id,
            items: Vec::new(),
            next_offset: None,
            loading: false,
            error: None,
        }
    }
}

pub struct UgoiraPlayback {
    pub illust_id: u64,
    pub frames: Vec<(egui::TextureHandle, u64)>,
    pub current_frame: usize,
    pub last_advance: Instant,
    pub playing: bool,
}

pub struct ViewerState {
    pub active_artwork: Option<Artwork>,
    pub open_seq: u64,
    pub open_source_rect: Option<egui::Rect>,
    pub open_anim_start: Option<Instant>,
    pub closing_start: Option<Instant>,
    pub current_page: usize,
    pub view_mode: ViewMode,
    pub quality: SizeTier,
    pub show_metadata: bool,
    pub show_comments: bool,
    pub history_stack: Vec<Artwork>,
    pub queue: Vec<Artwork>,
    pub scale: f32,
    pub pan: egui::Vec2,
    pub zoom_scroll_delta_y: f32,
    pub scroll_to_top: bool,
    pub last_prefetch_sig: Option<(u64, usize, SizeTier)>,
    pub last_hscroll_page: Option<(u64, usize)>,
    pub hscroll_offset: f32,
    pub saving_mode: Option<&'static str>,
    pub toast: Option<(String, Option<String>, bool, Instant)>,
    pub related: Option<RelatedState>,
    pub comments: Option<CommentsState>,
    pub ugoira: Option<UgoiraPlayback>,
    pub ugoira_loading: bool,
}

impl Default for ViewerState {
    fn default() -> Self {
        Self {
            active_artwork: None,
            open_seq: 0,
            open_source_rect: None,
            open_anim_start: None,
            closing_start: None,
            current_page: 0,
            view_mode: ViewMode::Single,
            quality: SizeTier::Large,
            show_metadata: true,
            show_comments: false,
            history_stack: Vec::new(),
            queue: Vec::new(),
            scale: 1.0,
            pan: egui::Vec2::ZERO,
            zoom_scroll_delta_y: 0.0,
            scroll_to_top: false,
            last_prefetch_sig: None,
            last_hscroll_page: None,
            hscroll_offset: 0.0,
            saving_mode: None,
            toast: None,
            related: None,
            comments: None,
            ugoira: None,
            ugoira_loading: false,
        }
    }
}

pub struct UiState {
    pub auth_status: AuthStatus,
    pub auth_loading: bool,
    pub auth_error: Option<String>,
    pub auth_open: bool,
    pub auth_advanced_open: bool,
    pub pkce_url_opened: Option<String>,
    pub pkce_code_input: String,
    pub refresh_token_input: String,
    pub phpsessid_input: String,

    pub settings_open: bool,
    pub shortcuts_open: bool,
    pub settings_nerd_open: bool,
    pub settings_status_msg: Option<String>,
    pub ui_zoom: f32, // 75.0 ..= 150.0
    pub prefetch_concurrency: usize,
    pub l2_max_gib: u64,

    pub feed_mode: FeedMode,
    pub feed_scroll_seq: u64,
    pub ranking_mode: RankingMode,
    pub bookmark_restrict: BookmarkRestrict,
    pub sort_mode: SearchSort,
    pub raw_artworks: Vec<Artwork>,
    pub filtered_artworks: Vec<Artwork>,
    pub next_offset: Option<String>,
    pub feed_loading: bool,
    pub feed_force_refreshing: bool,
    pub feed_predecoding_until: Option<Instant>,
    pub feed_load_started: Option<Instant>,
    pub feed_loader_progress: f32,
    pub feed_loading_more: bool,
    pub feed_error: Option<String>,
    pub active_feed_req_id: u64,
    pub auto_paginate_count: u8,
    pub feed_cache: HashMap<String, CachedFeed>,
    pub feed_cache_order: Vec<String>,
    pub pending_home_feed: Option<CachedFeed>,
    pub pending_home_shown_at: Option<Instant>,
    pub pending_home_fade_out_at: Option<Instant>,
    pub crossfade_alpha: f32,
    pub crossfade_start: Option<Instant>,

    pub query_text: String,
    pub last_submitted_query: String,
    pub query_error: Option<(String, Instant)>,
    pub info_toast: Option<(String, Instant)>,
    pub query_focused: bool,
    pub query_focus_requested: bool,
    pub query_select_all_requested: bool,
    pub query_cursor_requested: Option<usize>,
    pub query_changed_at: Option<Instant>,
    pub filter_dirty_at: Option<Instant>,
    pub local_filters: LocalFilters,
    pub presets: Vec<QueryPreset>,
    pub recent_searches: Vec<RecentSearch>,
    pub recent_idx: i32,
    pub ac_run_id: u64,
    pub ac_alias: Option<String>,
    pub ac_suggestions: Vec<Tag>,
    pub ac_related: Vec<Tag>,
    pub ac_idx: i32,
    pub ac_open: bool,
    pub tag_translations: HashMap<String, String>,

    pub blacklisted_tags: Vec<String>,
    pub bl_input: String,
    pub bl_ac_run_id: u64,
    pub bl_suggestions: Vec<Tag>,
    pub bl_related: Vec<Tag>,
    pub bl_idx: i32,
    pub bl_open: bool,

    pub history_entries: Vec<HistoryEntry>,
    pub history_range: HistoryRange,

    pub viewer: ViewerState,
    pub boot_started: Instant,
    pub splash_dismissed: bool,
    pub initial_images_ready: bool,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            auth_status: AuthStatus {
                has_refresh_token: false,
                has_phpsessid: false,
                is_authenticated: false,
                user_id: None,
                user_name: None,
            },
            auth_loading: false,
            auth_error: None,
            auth_open: false,
            auth_advanced_open: false,
            pkce_url_opened: None,
            pkce_code_input: String::new(),
            refresh_token_input: String::new(),
            phpsessid_input: String::new(),

            settings_open: false,
            shortcuts_open: false,
            settings_nerd_open: false,
            settings_status_msg: None,
            ui_zoom: 100.0,
            prefetch_concurrency: 4,
            l2_max_gib: 5,

            feed_mode: FeedMode::Recommended,
            feed_scroll_seq: 0,
            ranking_mode: RankingMode::Day,
            bookmark_restrict: BookmarkRestrict::Public,
            sort_mode: SearchSort::DateDesc,
            raw_artworks: Vec::new(),
            filtered_artworks: Vec::new(),
            next_offset: None,
            feed_loading: false,
            feed_force_refreshing: false,
            feed_predecoding_until: None,
            feed_load_started: None,
            feed_loader_progress: 0.1,
            feed_loading_more: false,
            feed_error: None,
            active_feed_req_id: 0,
            auto_paginate_count: 0,
            feed_cache: HashMap::new(),
            feed_cache_order: Vec::new(),
            pending_home_feed: None,
            pending_home_shown_at: None,
            pending_home_fade_out_at: None,
            crossfade_alpha: 1.0,
            crossfade_start: None,

            query_text: String::new(),
            last_submitted_query: String::new(),
            query_error: None,
            info_toast: None,
            query_focused: false,
            query_focus_requested: false,
            query_select_all_requested: false,
            query_cursor_requested: None,
            query_changed_at: None,
            filter_dirty_at: None,
            local_filters: LocalFilters::default(),
            presets: Vec::new(),
            recent_searches: Vec::new(),
            recent_idx: -1,
            ac_run_id: 0,
            ac_alias: None,
            ac_suggestions: Vec::new(),
            ac_related: Vec::new(),
            ac_idx: -1,
            ac_open: false,
            tag_translations: HashMap::new(),

            blacklisted_tags: Vec::new(),
            bl_input: String::new(),
            bl_ac_run_id: 0,
            bl_suggestions: Vec::new(),
            bl_related: Vec::new(),
            bl_idx: -1,
            bl_open: false,

            history_entries: Vec::new(),
            history_range: HistoryRange::All,

            viewer: ViewerState::default(),
            boot_started: Instant::now(),
            splash_dismissed: false,
            initial_images_ready: false,
        }
    }
}

impl UiState {
    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.info_toast = Some((msg.into(), Instant::now()));
    }

    pub fn cache_key_for(&self, mode: FeedMode) -> String {
        match mode {
            FeedMode::Ranking => format!("ranking:{}", self.ranking_mode.as_api_str()),
            FeedMode::Bookmarks => format!("bookmarks:{}", self.bookmark_restrict.as_api_str()),
            FeedMode::Search => format!(
                "search:{}:{}",
                self.query_text.trim(),
                match self.sort_mode {
                    SearchSort::DateDesc => "date_desc",
                    SearchSort::DateAsc => "date_asc",
                    SearchSort::PopularDesc => "popular_desc",
                }
            ),
            FeedMode::Recommended => "recommended".to_owned(),
            FeedMode::History => "history".to_owned(),
        }
    }

    pub fn set_cached_feed(&mut self, key: String, entry: CachedFeed) {
        self.feed_cache_order.retain(|k| k != &key);
        self.feed_cache_order.push(key.clone());
        self.feed_cache.insert(key, entry);
        while self.feed_cache_order.len() > 5 {
            let oldest = self.feed_cache_order.remove(0);
            self.feed_cache.remove(&oldest);
        }
    }

    pub fn is_blacklisted(&self, art: &Artwork) -> bool {
        if self.blacklisted_tags.is_empty() {
            return false;
        }
        art.tags.iter().any(|t| {
            let name = t.name.to_lowercase();
            let trans = t.translated_name.as_deref().unwrap_or("").to_lowercase();
            self.blacklisted_tags
                .iter()
                .any(|b| name == *b || (!trans.is_empty() && trans == *b))
        })
    }

    pub fn artwork_passes_active_filters(&self, art: &Artwork) -> bool {
        if self.is_blacklisted(art) {
            return false;
        }
        let query_active_for_local = self.feed_mode == FeedMode::Search
            && !self.query_text.trim().is_empty()
            && self.query_text.trim() == self.last_submitted_query.trim();

        let has_local_filter = query_active_for_local
            || self.local_filters.hide_ai
            || self.local_filters.min_bookmarks.is_some()
            || !matches!(self.local_filters.page_filter, PageFilter::All)
            || !matches!(self.local_filters.aspect_ratio, AspectFilter::All)
            || !matches!(self.local_filters.safety, SafetyFilter::All);

        if !has_local_filter {
            return true;
        }
        let q_for_ast = if query_active_for_local {
            self.query_text.as_str()
        } else {
            ""
        };
        if let Ok(ast) = parse_query(q_for_ast) {
            let effective_ast = if query_active_for_local
                && !self.local_filters.exact_tag_match
                && !ast_needs_local_tag_eval(&ast)
            {
                fpixiv_core::query::parser::QueryNode::MatchAll
            } else {
                ast
            };
            evaluate_artwork(&effective_ast, art, &self.local_filters)
        } else {
            true
        }
    }

    pub fn recompute_filtered(&mut self) {
        let mut list: Vec<Artwork> = self
            .raw_artworks
            .iter()
            .filter(|a| !self.is_blacklisted(a))
            .cloned()
            .collect();

        let query_active_for_local = self.feed_mode == FeedMode::Search
            && !self.query_text.trim().is_empty()
            && self.query_text.trim() == self.last_submitted_query.trim();

        let has_local_filter = query_active_for_local
            || self.local_filters.hide_ai
            || self.local_filters.min_bookmarks.is_some()
            || !matches!(self.local_filters.page_filter, PageFilter::All)
            || !matches!(self.local_filters.aspect_ratio, AspectFilter::All)
            || !matches!(self.local_filters.safety, SafetyFilter::All);

        if has_local_filter {
            let q_for_ast = if query_active_for_local {
                self.query_text.as_str()
            } else {
                ""
            };
            if let Ok(ast) = parse_query(q_for_ast) {
                let effective_ast = if query_active_for_local
                    && !self.local_filters.exact_tag_match
                    && !ast_needs_local_tag_eval(&ast)
                {
                    fpixiv_core::query::parser::QueryNode::MatchAll
                } else {
                    ast
                };
                list.retain(|art| evaluate_artwork(&effective_ast, art, &self.local_filters));
            }
        }

        match self.sort_mode {
            SearchSort::PopularDesc => {
                list.sort_by(|a, b| b.total_bookmarks.cmp(&a.total_bookmarks));
            }
            SearchSort::DateAsc if self.feed_mode != FeedMode::Search => {
                list.reverse();
            }
            _ => {}
        }

        self.filtered_artworks = list;
    }

    pub fn active_filter_count(&self) -> usize {
        let mut n = 0;
        if self.local_filters.hide_ai {
            n += 1;
        }
        if self.local_filters.exact_tag_match {
            n += 1;
        }
        if !matches!(self.local_filters.safety, SafetyFilter::All) {
            n += 1;
        }
        if !matches!(self.local_filters.aspect_ratio, AspectFilter::All) {
            n += 1;
        }
        if !matches!(self.local_filters.page_filter, PageFilter::All) {
            n += 1;
        }
        if self.local_filters.min_bookmarks.is_some() {
            n += 1;
        }
        n
    }

    pub fn filtered_history(&self) -> Vec<Artwork> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;
        let window_ms: Option<i64> = match self.history_range {
            HistoryRange::All => None,
            HistoryRange::Day => Some(24 * 60 * 60 * 1000),
            HistoryRange::Week => Some(7 * 24 * 60 * 60 * 1000),
            HistoryRange::Month => Some(30 * 24 * 60 * 60 * 1000),
        };
        self.history_entries
            .iter()
            .filter(|e| match window_ms {
                None => true,
                Some(w) => now_ms - e.viewed_at <= w,
            })
            .map(|e| e.artwork.clone())
            .collect()
    }
}

fn ast_needs_local_tag_eval(node: &fpixiv_core::query::parser::QueryNode) -> bool {
    use fpixiv_core::query::parser::QueryNode;
    match node {
        QueryNode::MatchAll | QueryNode::Tag(_) => false,
        QueryNode::Or(_) | QueryNode::Not(_) => true,
        QueryNode::And(children) => children.iter().any(ast_needs_local_tag_eval),
    }
}
