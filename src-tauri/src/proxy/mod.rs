pub mod client;
pub mod singleflight;

use std::str::FromStr;
use std::sync::Arc;
use std::time::Instant;
use tauri::http::{header, Request, Response, StatusCode};
use tokio_util::sync::CancellationToken;
use tracing::{debug, warn};
use url::Url;

use crate::cache::{CacheHitSource, TwoTierCache};
use crate::error::{AppError, AppResult};
use crate::models::{CacheKey, CachedImage, SizeTier};
use singleflight::Singleflight;

/// Parsed components of a `pximg://asset/<tier>/<illust_id>_p<page>.<ext>?url=<encoded_url>` URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PximgRequest {
    pub key: CacheKey,
    pub ext: String,
    pub upstream_url: String,
}

/// Core image proxy combining the shared HTTP/2 `reqwest::Client`,
/// singleflight deduplication, and the two-tier L1/L2 cache.
#[derive(Clone)]
pub struct ImageProxy {
    pub client: reqwest::Client,
    pub cache: TwoTierCache,
    pub singleflight: Singleflight,
}

impl ImageProxy {
    pub fn new(client: reqwest::Client, cache: TwoTierCache) -> Self {
        Self {
            client,
            cache,
            singleflight: Singleflight::new(),
        }
    }

    /// Resolves an image via `L1 -> L2 -> Network (singleflight-deduplicated)`.
    pub async fn get_or_fetch(&self, key: &CacheKey, upstream_url: &str) -> AppResult<CachedImage> {
        let (img, _) = self
            .get_or_fetch_with_source_cancellable(key, upstream_url, CancellationToken::new())
            .await?;
        Ok(img)
    }

    /// Cancellable variant used by the prefetcher so cancelled tasks release slots immediately
    /// without failing any UI waiter sharing the same singleflight key.
    pub async fn get_or_fetch_cancellable(
        &self,
        key: &CacheKey,
        upstream_url: &str,
        cancel: CancellationToken,
    ) -> AppResult<CachedImage> {
        let (img, _) = self
            .get_or_fetch_with_source_cancellable(key, upstream_url, cancel)
            .await?;
        Ok(img)
    }

    /// Resolves an image via `L1 -> L2 -> Network`, returning the hit source and logging timing.
    pub async fn get_or_fetch_with_source(
        &self,
        key: &CacheKey,
        upstream_url: &str,
    ) -> AppResult<(CachedImage, CacheHitSource)> {
        self.get_or_fetch_with_source_cancellable(key, upstream_url, CancellationToken::new())
            .await
    }

    async fn get_or_fetch_with_source_cancellable(
        &self,
        key: &CacheKey,
        upstream_url: &str,
        cancel: CancellationToken,
    ) -> AppResult<(CachedImage, CacheHitSource)> {
        let started = Instant::now();
        if cancel.is_cancelled() {
            return Err(AppError::SingleflightCancelled);
        }
        if let Some((hit, source)) = self.cache.get_with_source(key).await? {
            debug!(
                key = %key.as_storage_key(),
                source = source.as_str(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                bytes = hit.bytes.len(),
                "pximg served"
            );
            return Ok((hit, source));
        }

        let storage_key = key.as_storage_key();
        let cache = self.cache.clone();
        let client = self.client.clone();
        let key_owned = key.clone();
        let url_owned = upstream_url.to_owned();

        let img = self
            .singleflight
            .do_work_cancellable(&storage_key, cancel, move || async move {
                // Re-check cache in case a previous flight just populated it.
                if let Some(hit) = cache.get(&key_owned).await? {
                    return Ok(hit);
                }

                let resp = {
                    let mut last_resp = None;
                    for attempt in 0..=1u32 {
                        let r = client.get(&url_owned).send().await?;
                        let code = r.status().as_u16();
                        if matches!(code, 429 | 502 | 503) && attempt == 0 {
                            let delay = r
                                .headers()
                                .get(reqwest::header::RETRY_AFTER)
                                .and_then(|v| v.to_str().ok())
                                .and_then(|s| s.trim().parse::<u64>().ok())
                                .map(|s| std::time::Duration::from_secs(s.clamp(1, 5)))
                                .unwrap_or_else(|| std::time::Duration::from_millis(600));
                            tokio::time::sleep(delay).await;
                            continue;
                        }
                        last_resp = Some(r);
                        break;
                    }
                    last_resp.expect("loop always produces a response or returns early")
                };
                let status = resp.status();
                if !status.is_success() {
                    return Err(AppError::UpstreamStatus {
                        status: status.as_u16(),
                        url: url_owned,
                    });
                }

                let content_type = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_owned)
                    .unwrap_or_else(|| mime_from_url(&url_owned).to_owned());

                let bytes = resp.bytes().await?;
                let image = CachedImage {
                    bytes,
                    content_type,
                };

                if let Err(e) = cache.put(&key_owned, &image).await {
                    warn!("Failed to store {} in cache: {}", key_owned.as_storage_key(), e);
                }

                Ok(image)
            })
            .await?;

        debug!(
            key = %storage_key,
            source = CacheHitSource::Network.as_str(),
            elapsed_ms = started.elapsed().as_millis() as u64,
            bytes = img.bytes.len(),
            "pximg served"
        );
        Ok((img, CacheHitSource::Network))
    }
}

/// Parses a `pximg://asset/<tier>/<illust_id>_p<page>.<ext>?url=<encoded_url>` URI.
pub fn parse_pximg_uri(uri_str: &str) -> AppResult<PximgRequest> {
    let parsed = Url::parse(uri_str).map_err(|e| AppError::InvalidUri(e.to_string()))?;

    let host = parsed.host_str().unwrap_or_default();
    if host != "asset" {
        return Err(AppError::InvalidUri(format!(
            "expected host 'asset', got '{host}'"
        )));
    }

    let mut segments = parsed
        .path_segments()
        .ok_or_else(|| AppError::InvalidUri("missing path segments".into()))?;

    let tier_str = segments
        .next()
        .ok_or_else(|| AppError::InvalidUri("missing size tier".into()))?;
    let tier = SizeTier::from_str(tier_str).map_err(AppError::InvalidUri)?;

    let filename = segments
        .next()
        .ok_or_else(|| AppError::InvalidUri("missing asset filename".into()))?;

    let (stem, ext) = filename
        .rsplit_once('.')
        .ok_or_else(|| AppError::InvalidUri(format!("missing extension in '{filename}'")))?;

    let (illust_str, page_str) = stem
        .rsplit_once("_p")
        .ok_or_else(|| AppError::InvalidUri(format!("expected <illust_id>_p<page>, got '{stem}'")))?;

    let illust_id: u64 = illust_str
        .parse()
        .map_err(|_| AppError::InvalidUri(format!("invalid illust_id '{illust_str}'")))?;
    let page_index: u32 = page_str
        .parse()
        .map_err(|_| AppError::InvalidUri(format!("invalid page_index '{page_str}'")))?;

    let upstream_url = parsed
        .query_pairs()
        .find(|(k, _)| k == "url")
        .map(|(_, v)| v.into_owned())
        .ok_or_else(|| AppError::InvalidUri("missing 'url' query parameter".into()))?;

    validate_upstream_url(&upstream_url)?;

    Ok(PximgRequest {
        key: CacheKey::new(illust_id, page_index, tier),
        ext: ext.to_ascii_lowercase(),
        upstream_url,
    })
}

fn validate_upstream_url(raw: &str) -> AppResult<()> {
    let url = Url::parse(raw).map_err(|e| AppError::InvalidUri(format!("invalid upstream url: {e}")))?;
    if url.scheme() != "https" {
        return Err(AppError::InvalidUri("upstream url must use https".into()));
    }
    let host = url.host_str().unwrap_or_default();
    if host != "i.pximg.net" && host != "s.pximg.net" && !host.ends_with(".pximg.net") {
        return Err(AppError::InvalidUri(format!(
            "disallowed upstream host '{host}'"
        )));
    }
    Ok(())
}

pub fn mime_from_ext(ext: &str) -> &'static str {
    match ext.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "avif" => "image/avif",
        _ => "application/octet-stream",
    }
}

fn mime_from_url(url: &str) -> &'static str {
    let path = url.split('?').next().unwrap_or(url);
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    mime_from_ext(ext)
}

/// Handles an incoming `pximg://` Tauri URI protocol request asynchronously.
pub async fn handle_pximg_request(
    proxy: Arc<ImageProxy>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let uri_str = request.uri().to_string();
    let parsed = match parse_pximg_uri(&uri_str) {
        Ok(req) => req,
        Err(e) => {
            return error_response(StatusCode::BAD_REQUEST, e.to_string());
        }
    };

    match proxy.get_or_fetch_with_source(&parsed.key, &parsed.upstream_url).await {
        Ok((img, source)) => {
            let content_type = if img.content_type.is_empty() {
                mime_from_ext(&parsed.ext).to_owned()
            } else {
                img.content_type
            };

            Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, content_type)
                .header(header::CACHE_CONTROL, "public, max-age=31536000, immutable")
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header("X-Cache-Source", source.as_str())
                .body(img.bytes.to_vec())
                .unwrap_or_else(|e| error_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
        }
        Err(AppError::UpstreamStatus { status, .. }) => {
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
            error_response(code, format!("upstream returned {status}"))
        }
        Err(e) => {
            warn!("pximg:// proxy error for {}: {}", uri_str, e);
            error_response(StatusCode::BAD_GATEWAY, e.to_string())
        }
    }
}

fn error_response(status: StatusCode, msg: String) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .body(msg.into_bytes())
        .expect("valid error response")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_pximg_uri() {
        let raw = "pximg://asset/large/123456_p2.jpg?url=https%3A%2F%2Fi.pximg.net%2Fimg-master%2Fimg%2F2024%2F01%2F01%2F123456_p2_master1200.jpg";
        let req = parse_pximg_uri(raw).expect("valid pximg uri");
        assert_eq!(req.key, CacheKey::new(123456, 2, SizeTier::Large));
        assert_eq!(req.ext, "jpg");
        assert_eq!(
            req.upstream_url,
            "https://i.pximg.net/img-master/img/2024/01/01/123456_p2_master1200.jpg"
        );
    }

    #[test]
    fn rejects_non_pximg_upstream_host() {
        let raw = "pximg://asset/large/123_p0.jpg?url=https%3A%2F%2Fevil.example.com%2Fimg.jpg";
        assert!(parse_pximg_uri(raw).is_err());
    }

    #[test]
    fn mime_type_detection() {
        assert_eq!(mime_from_ext("jpg"), "image/jpeg");
        assert_eq!(mime_from_ext("PNG"), "image/png");
        assert_eq!(mime_from_ext("webp"), "image/webp");
    }
}
