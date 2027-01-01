use serde::Deserialize;
use url::Url;

use crate::models::{Artwork, Comment, PageUrls, PaginatedArtworks, PaginatedComments, Tag};

#[derive(Debug, Deserialize)]
pub struct RawIllustsResponse {
    pub illusts: Vec<RawIllust>,
    pub next_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawIllustDetailResponse {
    pub illust: RawIllust,
}

#[derive(Debug, Deserialize)]
pub struct RawIllust {
    pub id: u64,
    pub title: String,
    pub user: RawUser,
    pub tags: Vec<RawTag>,
    pub width: u32,
    pub height: u32,
    pub page_count: u32,
    pub image_urls: RawImageUrls,
    pub meta_single_page: RawMetaSinglePage,
    pub meta_pages: Vec<RawMetaPage>,
    pub total_bookmarks: u32,
    pub total_view: u32,
    #[serde(default)]
    pub illust_ai_type: u8,
    #[serde(default)]
    pub is_bookmarked: bool,
    #[serde(default, rename = "type")]
    pub illust_type: String,
    pub create_date: String,
}

#[derive(Debug, Deserialize)]
pub struct RawUser {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct RawTag {
    pub name: String,
    pub translated_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawImageUrls {
    pub square_medium: String,
    pub medium: String,
    pub large: String,
}

#[derive(Debug, Deserialize)]
pub struct RawMetaSinglePage {
    pub original_image_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawMetaPage {
    pub image_urls: RawMetaPageUrls,
}

#[derive(Debug, Deserialize)]
pub struct RawMetaPageUrls {
    pub square_medium: String,
    pub medium: String,
    pub large: String,
    pub original: String,
}

#[derive(Debug, Deserialize)]
pub struct RawCommentsResponse {
    pub comments: Vec<RawComment>,
    pub next_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawAutocompleteResponse {
    pub tags: Vec<RawTag>,
}

#[derive(Debug, Deserialize)]
pub struct RawAjaxSearchResponse {
    #[serde(default)]
    pub body: Option<RawAjaxSearchBody>,
}

#[derive(Debug, Deserialize)]
pub struct RawAjaxSearchBody {
    #[serde(default, rename = "relatedTags")]
    pub related_tags: Vec<String>,
    #[serde(default, rename = "tagTranslation")]
    pub tag_translation: std::collections::HashMap<String, RawTagTranslation>,
}

#[derive(Debug, Deserialize)]
pub struct RawTagTranslation {
    #[serde(default)]
    pub en: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawComment {
    pub id: u64,
    pub comment: String,
    pub date: String,
    pub user: RawCommentUser,
    #[serde(default)]
    pub has_replies: bool,
    #[serde(default)]
    pub stamp: Option<RawCommentStamp>,
}

#[derive(Debug, Deserialize)]
pub struct RawCommentStamp {
    #[serde(default)]
    pub stamp_url: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RawCommentUser {
    pub id: u64,
    pub name: String,
    pub profile_image_urls: RawProfileImageUrls,
}

#[derive(Debug, Deserialize)]
pub struct RawProfileImageUrls {
    pub medium: String,
}

impl From<RawIllust> for Artwork {
    fn from(raw: RawIllust) -> Self {
        let pages = if raw.meta_pages.is_empty() {
            let original = raw
                .meta_single_page
                .original_image_url
                .unwrap_or_else(|| raw.image_urls.large.clone());
            vec![PageUrls {
                square_medium: raw.image_urls.square_medium,
                medium: raw.image_urls.medium,
                large: raw.image_urls.large,
                original,
            }]
        } else {
            raw.meta_pages
                .into_iter()
                .map(|p| PageUrls {
                    square_medium: p.image_urls.square_medium,
                    medium: p.image_urls.medium,
                    large: p.image_urls.large,
                    original: p.image_urls.original,
                })
                .collect()
        };

        let tags = raw
            .tags
            .into_iter()
            .map(|t| Tag {
                name: t.name,
                translated_name: t.translated_name,
            })
            .collect();

        Self {
            id: raw.id,
            title: raw.title,
            user_id: raw.user.id,
            user_name: raw.user.name,
            tags,
            width: raw.width,
            height: raw.height,
            page_count: raw.page_count,
            pages,
            total_bookmarks: raw.total_bookmarks,
            total_view: raw.total_view,
            is_ai_generated: raw.illust_ai_type == 2,
            is_bookmarked: raw.is_bookmarked,
            is_ugoira: raw.illust_type == "ugoira",
            create_date: raw.create_date,
        }
    }
}

impl From<RawIllustsResponse> for PaginatedArtworks {
    fn from(raw: RawIllustsResponse) -> Self {
        Self {
            items: raw.illusts.into_iter().map(Artwork::from).collect(),
            next_offset: raw.next_url.as_deref().and_then(extract_next_offset),
        }
    }
}

impl From<RawCommentsResponse> for PaginatedComments {
    fn from(raw: RawCommentsResponse) -> Self {
        Self {
            items: raw
                .comments
                .into_iter()
                .map(|c| Comment {
                    id: c.id,
                    comment: c.comment,
                    date: c.date,
                    user_id: c.user.id,
                    user_name: c.user.name,
                    user_avatar_url: c.user.profile_image_urls.medium,
                    has_replies: c.has_replies,
                    stamp_url: c.stamp.and_then(|s| s.stamp_url),
                })
                .collect(),
            next_offset: raw.next_url.as_deref().and_then(extract_next_offset),
        }
    }
}

/// Extracts `offset` (or `max_bookmark_id`) query parameter from Pixiv's `next_url`.
pub fn extract_next_offset(next_url: &str) -> Option<String> {
    let parsed = Url::parse(next_url).ok()?;
    for key in ["offset", "max_bookmark_id"] {
        if let Some((_, val)) = parsed.query_pairs().find(|(k, _)| k == key) {
            return Some(val.into_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_single_page_ai_illust() {
        let json = r#"{
            "illusts": [{
                "id": 998877,
                "title": "Sunset Sky",
                "user": { "id": 42, "name": "ArtistA" },
                "tags": [{ "name": "landscape", "translated_name": "Landscape" }],
                "width": 1920,
                "height": 1080,
                "page_count": 1,
                "image_urls": {
                    "square_medium": "https://i.pximg.net/sq.jpg",
                    "medium": "https://i.pximg.net/med.jpg",
                    "large": "https://i.pximg.net/lg.jpg"
                },
                "meta_single_page": {
                    "original_image_url": "https://i.pximg.net/orig.png"
                },
                "meta_pages": [],
                "total_bookmarks": 500,
                "total_view": 2000,
                "illust_ai_type": 2,
                "is_bookmarked": true,
                "create_date": "2026-01-01T00:00:00+09:00"
            }],
            "next_url": "https://app-api.pixiv.net/v1/search/illust?word=sunset&offset=30"
        }"#;

        let raw: RawIllustsResponse = serde_json::from_str(json).unwrap();
        let res: PaginatedArtworks = raw.into();
        assert_eq!(res.next_offset.as_deref(), Some("30"));
        assert_eq!(res.items.len(), 1);
        let art = &res.items[0];
        assert_eq!(art.id, 998877);
        assert!(art.is_ai_generated);
        assert!(art.is_bookmarked);
        assert_eq!(art.pages.len(), 1);
        assert_eq!(art.pages[0].original, "https://i.pximg.net/orig.png");
    }

    #[test]
    fn normalizes_multi_page_illust_and_max_bookmark_id() {
        let json = r#"{
            "illusts": [{
                "id": 112233,
                "title": "Comic",
                "user": { "id": 7, "name": "ArtistB" },
                "tags": [],
                "width": 800,
                "height": 1200,
                "page_count": 2,
                "image_urls": {
                    "square_medium": "https://i.pximg.net/sq.jpg",
                    "medium": "https://i.pximg.net/med.jpg",
                    "large": "https://i.pximg.net/lg.jpg"
                },
                "meta_single_page": {},
                "meta_pages": [
                    { "image_urls": { "square_medium": "s0", "medium": "m0", "large": "l0", "original": "o0" } },
                    { "image_urls": { "square_medium": "s1", "medium": "m1", "large": "l1", "original": "o1" } }
                ],
                "total_bookmarks": 10,
                "total_view": 100,
                "illust_ai_type": 1,
                "is_bookmarked": false,
                "create_date": "2026-01-02T00:00:00+09:00"
            }],
            "next_url": "https://app-api.pixiv.net/v1/user/bookmarks/illust?max_bookmark_id=777666"
        }"#;

        let raw: RawIllustsResponse = serde_json::from_str(json).unwrap();
        let res: PaginatedArtworks = raw.into();
        assert_eq!(res.next_offset.as_deref(), Some("777666"));
        assert!(!res.items[0].is_ai_generated);
        assert_eq!(res.items[0].pages.len(), 2);
        assert_eq!(res.items[0].pages[1].original, "o1");
    }

    #[test]
    fn normalizes_comments_response() {
        let json = r#"{
            "comments": [{
                "id": 555,
                "comment": "Great art!",
                "date": "2026-01-03T12:00:00+09:00",
                "user": {
                    "id": 99,
                    "name": "Viewer",
                    "profile_image_urls": { "medium": "https://s.pximg.net/avatar.jpg" }
                },
                "has_replies": true
            }],
            "next_url": null
        }"#;

        let raw: RawCommentsResponse = serde_json::from_str(json).unwrap();
        let res: PaginatedComments = raw.into();
        assert!(res.next_offset.is_none());
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].user_avatar_url, "https://s.pximg.net/avatar.jpg");
        assert!(res.items[0].has_replies);
    }
}
