pub mod auth;
pub mod normalize;

use moka::future::Cache;
use reqwest::Client;
use std::sync::Arc;
use std::time::Duration;

use crate::error::{AppError, AppResult};
use crate::models::{
    Artwork, AuthStatus, PaginatedArtworks, PaginatedComments, SearchParams, SearchSort,
    SearchTarget, Tag, UgoiraFrame, UgoiraMetadata,
};
use auth::{AuthManager, APP_API_USER_AGENT};
use normalize::{
    RawAjaxSearchResponse, RawAutocompleteResponse, RawCommentsResponse, RawIllustDetailResponse,
    RawIllustsResponse,
};
use tracing::warn;

const APP_API_BASE: &str = "https://app-api.pixiv.net";

/// Lean Pixiv API client built directly on the shared `reqwest` HTTP/2 connection pool.
#[derive(Clone)]
pub struct PixivClient {
    client: Client,
    pub auth: Arc<AuthManager>,
    /// In-memory TTL cache (5 minutes) for lazy-loaded comment pages.
    comments_cache: Cache<String, PaginatedComments>,
    /// In-memory TTL cache (5 minutes) for `ajax/search/artworks/{term}?lang=en` relatedTags.
    related_tags_cache: Cache<String, Vec<Tag>>,
}

impl PixivClient {
    pub fn new(client: Client) -> Self {
        let auth = Arc::new(AuthManager::new(client.clone()));
        let comments_cache = Cache::builder()
            .max_capacity(256)
            .time_to_live(Duration::from_secs(300))
            .build();
        let related_tags_cache = Cache::builder()
            .max_capacity(256)
            .time_to_live(Duration::from_secs(300))
            .build();

        Self {
            client,
            auth,
            comments_cache,
            related_tags_cache,
        }
    }

    pub async fn search_illusts(&self, params: SearchParams) -> AppResult<PaginatedArtworks> {
        let target = match params.search_target.unwrap_or(SearchTarget::PartialMatchForTags) {
            SearchTarget::PartialMatchForTags => "partial_match_for_tags",
            SearchTarget::ExactMatchForTags => "exact_match_for_tags",
            SearchTarget::TitleAndCaption => "title_and_caption",
        };
        let is_popular = matches!(params.sort, Some(SearchSort::PopularDesc));
        let sort_str = match params.sort.unwrap_or(SearchSort::DateDesc) {
            SearchSort::DateDesc => "date_desc",
            SearchSort::DateAsc => "date_asc",
            SearchSort::PopularDesc => "popular_desc",
        };

        let mut query = vec![
            ("word", params.word.clone()),
            ("search_target", target.to_owned()),
            ("sort", sort_str.to_owned()),
            ("filter", "for_android".to_owned()),
        ];
        if let Some(ref offset) = params.offset {
            query.push(("offset", offset.clone()));
        }

        match self
            .get_app_api::<RawIllustsResponse, _>("/v1/search/illust", &query)
            .await
        {
            Ok(raw) => Ok(raw.into()),
            Err(AppError::ApiError { status, .. }) if is_popular && (status == 400 || status == 403) => {
                // Free Pixiv accounts cannot use server-side popular_desc; fall back to date_desc
                // and let the client sort loaded results by total_bookmarks descending.
                let mut fallback_query = vec![
                    ("word", params.word),
                    ("search_target", target.to_owned()),
                    ("sort", "date_desc".to_owned()),
                    ("filter", "for_android".to_owned()),
                ];
                if let Some(offset) = params.offset {
                    fallback_query.push(("offset", offset));
                }
                let raw: RawIllustsResponse = self
                    .get_app_api("/v1/search/illust", &fallback_query)
                    .await?;
                Ok(raw.into())
            }
            Err(e) => Err(e),
        }
    }

    /// Autocompletes Pixiv tags via App API `/v2/search/autocomplete`.
    pub async fn autocomplete_tags(&self, word: &str) -> AppResult<Vec<Tag>> {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }

        let app_query = [
            ("word", trimmed.to_owned()),
            ("merge_plain_keyword_results", "true".to_owned()),
        ];
        match self
            .get_app_api::<RawAutocompleteResponse, _>("/v2/search/autocomplete", &app_query)
            .await
        {
            Ok(app) => Ok(app
                .tags
                .into_iter()
                .map(|t| Tag {
                    name: t.name,
                    translated_name: t.translated_name,
                })
                .collect()),
            Err(e) => {
                warn!("App autocomplete failed for '{}': {}", trimmed, e);
                Ok(Vec::new())
            }
        }
    }

    /// Fetches `body.relatedTags` (with English `tagTranslation`) from
    /// `https://www.pixiv.net/ajax/search/artworks/{term}?lang=en`
    /// with a 5-minute TTL cache, removing duplicates and the typed term itself.
    pub async fn fetch_related_search_tags(&self, word: &str) -> Vec<Tag> {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let cache_key = trimmed.to_ascii_lowercase();
        if let Some(cached) = self.related_tags_cache.get(&cache_key).await {
            return cached;
        }

        let encoded: String = url::form_urlencoded::byte_serialize(trimmed.as_bytes()).collect();
        let url = format!("https://www.pixiv.net/ajax/search/artworks/{encoded}?lang=en");

        let resp = match self.client.get(&url).send().await {
            Ok(r) => r,
            Err(e) => {
                warn!("Related tag request failed for '{}': {}", trimmed, e);
                return Vec::new();
            }
        };

        if !resp.status().is_success() {
            warn!(
                "Related tag request returned HTTP {} for '{}'",
                resp.status().as_u16(),
                trimmed
            );
            return Vec::new();
        }

        let raw: RawAjaxSearchResponse = match resp.json().await {
            Ok(parsed) => parsed,
            Err(e) => {
                warn!("Failed to parse relatedTags JSON for '{}': {}", trimmed, e);
                return Vec::new();
            }
        };

        let mut seen = std::collections::HashSet::new();
        seen.insert(cache_key.clone());
        let mut out = Vec::new();

        if let Some(body) = raw.body {
            let translations = body.tag_translation;

            // Prioritize Japanese tags whose English translation matches the typed query
            let mut tr_matches: Vec<(bool, String, String)> = translations
                .iter()
                .filter_map(|(jp, t)| {
                    let en = t.en.as_deref()?.trim();
                    if en.is_empty() || en.eq_ignore_ascii_case(jp) {
                        return None;
                    }
                    let en_lower = en.to_ascii_lowercase();
                    if en_lower == cache_key {
                        Some((true, jp.clone(), en.to_owned()))
                    } else if en_lower.starts_with(&cache_key) || en_lower.contains(&cache_key) {
                        Some((false, jp.clone(), en.to_owned()))
                    } else {
                        None
                    }
                })
                .collect();
            tr_matches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, jp, en) in tr_matches {
                let norm = jp.trim().to_ascii_lowercase();
                if !norm.is_empty() && seen.insert(norm) {
                    out.push(Tag {
                        name: jp,
                        translated_name: Some(en),
                    });
                }
            }

            for tag in body.related_tags {
                let norm = tag.trim().to_ascii_lowercase();
                if !norm.is_empty() && seen.insert(norm) {
                    let translated_name = translations
                        .get(&tag)
                        .and_then(|t| t.en.as_deref())
                        .map(str::trim)
                        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(&tag))
                        .map(str::to_owned);
                    out.push(Tag {
                        name: tag,
                        translated_name,
                    });
                }
            }
        }

        self.related_tags_cache.insert(cache_key, out.clone()).await;
        out
    }

    pub async fn get_recommended_illusts(
        &self,
        offset: Option<String>,
    ) -> AppResult<PaginatedArtworks> {
        let mut query = vec![
            ("filter", "for_android".to_owned()),
            ("include_ranking_illusts", "false".to_owned()),
        ];
        if let Some(off) = offset {
            query.push(("offset", off));
        }
        let raw: RawIllustsResponse = self.get_app_api("/v1/illust/recommended", &query).await?;
        Ok(raw.into())
    }

    pub async fn get_ranking_illusts(
        &self,
        mode: &str,
        offset: Option<String>,
    ) -> AppResult<PaginatedArtworks> {
        let mut query = vec![
            ("mode", mode.to_owned()),
            ("filter", "for_android".to_owned()),
        ];
        if let Some(off) = offset {
            query.push(("offset", off));
        }
        let raw: RawIllustsResponse = self.get_app_api("/v1/illust/ranking", &query).await?;
        Ok(raw.into())
    }

    pub async fn get_user_bookmarks(
        &self,
        restrict: &str,
        max_bookmark_id: Option<String>,
    ) -> AppResult<PaginatedArtworks> {
        let user_id = self.auth.current_user_id().await?;
        let mut query = vec![
            ("user_id", user_id.to_string()),
            ("restrict", restrict.to_owned()),
            ("filter", "for_android".to_owned()),
        ];
        if let Some(max_id) = max_bookmark_id {
            query.push(("max_bookmark_id", max_id));
        }
        let raw: RawIllustsResponse = self
            .get_app_api("/v1/user/bookmarks/illust", &query)
            .await?;
        Ok(raw.into())
    }

    pub async fn get_illust_detail(&self, illust_id: u64) -> AppResult<Artwork> {
        let query = [("illust_id", illust_id.to_string())];
        let raw: RawIllustDetailResponse = self.get_app_api("/v1/illust/detail", &query).await?;
        Ok(raw.illust.into())
    }

    pub async fn get_related_illusts(
        &self,
        illust_id: u64,
        offset: Option<String>,
    ) -> AppResult<PaginatedArtworks> {
        let mut query = vec![
            ("illust_id", illust_id.to_string()),
            ("filter", "for_android".to_owned()),
        ];
        if let Some(off) = offset {
            query.push(("offset", off));
        }
        let raw: RawIllustsResponse = self.get_app_api("/v2/illust/related", &query).await?;
        Ok(raw.into())
    }

    pub async fn set_bookmark(
        &self,
        illust_id: u64,
        bookmarked: bool,
        restrict: Option<&str>,
    ) -> AppResult<()> {
        let restrict_val = match restrict {
            Some("private") => "private",
            _ => "public",
        };
        let (path, form) = if bookmarked {
            (
                "/v2/illust/bookmark/add",
                vec![
                    ("illust_id", illust_id.to_string()),
                    ("restrict", restrict_val.to_owned()),
                ],
            )
        } else {
            (
                "/v1/illust/bookmark/delete",
                vec![("illust_id", illust_id.to_string())],
            )
        };

        let url = format!("{APP_API_BASE}{path}");
        for attempt in 0..=2u32 {
            let token = self.auth.get_valid_access_token().await?;
            let resp = self
                .client
                .post(&url)
                .bearer_auth(token)
                .header("User-Agent", APP_API_USER_AGENT)
                .header("Accept-Language", "en-US")
                .form(&form)
                .send()
                .await?;

            let status = resp.status();
            if status.is_success() {
                return Ok(());
            }
            if status.as_u16() == 401 && attempt == 0 {
                self.auth.invalidate_session().await;
                continue;
            }
            if matches!(status.as_u16(), 429 | 502 | 503) && attempt < 2 {
                let delay = retry_delay_from_headers(resp.headers(), attempt);
                tokio::time::sleep(delay).await;
                continue;
            }
            let message = resp.text().await.unwrap_or_default();
            return Err(AppError::ApiError {
                status: status.as_u16(),
                message,
            });
        }
        unreachable!()
    }

    /// Lazy-loaded comments endpoint with 5-minute in-memory TTL cache.
    pub async fn get_illust_comments(
        &self,
        illust_id: u64,
        offset: Option<String>,
    ) -> AppResult<PaginatedComments> {
        let cache_key = format!("{illust_id}:{}", offset.as_deref().unwrap_or("0"));
        if let Some(cached) = self.comments_cache.get(&cache_key).await {
            return Ok(cached);
        }

        let mut query = vec![("illust_id", illust_id.to_string())];
        if let Some(off) = offset {
            query.push(("offset", off));
        }

        let raw: RawCommentsResponse = self.get_app_api("/v3/illust/comments", &query).await?;
        let page: PaginatedComments = raw.into();
        self.comments_cache.insert(cache_key, page.clone()).await;
        Ok(page)
    }

    /// Fetches Ugoira frame timings and zip URL for an animated artwork.
    pub async fn get_ugoira_metadata(&self, illust_id: u64) -> AppResult<UgoiraMetadata> {
        #[derive(serde::Deserialize)]
        struct RawUgoiraResp {
            ugoira_metadata: RawUgoiraMeta,
        }
        #[derive(serde::Deserialize)]
        struct RawUgoiraMeta {
            zip_urls: RawUgoiraZipUrls,
            frames: Vec<UgoiraFrame>,
        }
        #[derive(serde::Deserialize)]
        struct RawUgoiraZipUrls {
            medium: String,
        }

        let query = vec![("illust_id", illust_id.to_string())];
        let raw: RawUgoiraResp = self.get_app_api("/v1/ugoira/metadata", &query).await?;
        Ok(UgoiraMetadata {
            zip_url: raw.ugoira_metadata.zip_urls.medium,
            frames: raw.ugoira_metadata.frames,
        })
    }

    /// Downloads an Ugoira zip archive from `i.pximg.net` with the required Referer header.
    pub async fn fetch_ugoira_zip(&self, zip_url: &str) -> AppResult<Vec<u8>> {
        let resp = self
            .client
            .get(zip_url)
            .header("Referer", "https://www.pixiv.net/")
            .send()
            .await?;
        if !resp.status().is_success() {
            return Err(AppError::ApiError {
                status: resp.status().as_u16(),
                message: "failed to download ugoira zip".into(),
            });
        }
        Ok(resp.bytes().await?.to_vec())
    }

    /// Tests connectivity using the stored OAuth refresh token (and/or PHPSESSID).
    pub async fn test_connection(&self) -> AppResult<AuthStatus> {
        if self.auth.load_refresh_token().await?.is_some() {
            let _ = self.auth.get_valid_access_token().await?;
            return Ok(self.auth.status().await);
        }

        if let Some(phpsessid) = self.auth.load_phpsessid().await? {
            let resp = self
                .client
                .get("https://www.pixiv.net/ajax/user/extra")
                .header("Cookie", format!("PHPSESSID={phpsessid}"))
                .send()
                .await?;
            if !resp.status().is_success() {
                return Err(AppError::AuthFailed(format!(
                    "Web session check returned HTTP {}",
                    resp.status().as_u16()
                )));
            }
            return Ok(self.auth.status().await);
        }

        Err(AppError::AuthRequired(
            "No refresh token or PHPSESSID configured".into(),
        ))
    }

    async fn get_app_api<T, Q>(&self, path: &str, query: &Q) -> AppResult<T>
    where
        T: serde::de::DeserializeOwned,
        Q: serde::Serialize + ?Sized,
    {
        let url = format!("{APP_API_BASE}{path}");
        let mut refreshed_401 = false;

        for attempt in 0..=2u32 {
            let token = self.auth.get_valid_access_token().await?;
            let resp = self
                .client
                .get(&url)
                .bearer_auth(token)
                .header("User-Agent", APP_API_USER_AGENT)
                .header("App-OS", "android")
                .header("App-OS-Version", "11")
                .header("App-Version", "5.0.234")
                .header("Accept-Language", "en-US")
                .query(query)
                .send()
                .await?;

            let status = resp.status();
            if status.is_success() {
                return Ok(resp.json().await?);
            }
            if status.as_u16() == 401 && !refreshed_401 {
                refreshed_401 = true;
                self.auth.invalidate_session().await;
                continue;
            }
            if matches!(status.as_u16(), 429 | 502 | 503) && attempt < 2 {
                let delay = retry_delay_from_headers(resp.headers(), attempt);
                tokio::time::sleep(delay).await;
                continue;
            }

            let message = resp.text().await.unwrap_or_default();
            return Err(AppError::ApiError {
                status: status.as_u16(),
                message,
            });
        }
        unreachable!()
    }
}

fn retry_delay_from_headers(headers: &reqwest::header::HeaderMap, attempt: u32) -> Duration {
    if let Some(secs) = headers
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
    {
        return Duration::from_secs(secs.clamp(1, 10));
    }
    Duration::from_millis(500 * (attempt as u64 + 1))
}
