use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Artwork {
    pub id: u64,
    pub title: String,
    pub user_id: u64,
    pub user_name: String,
    pub tags: Vec<Tag>,
    pub width: u32,
    pub height: u32,
    pub page_count: u32,
    pub pages: Vec<PageUrls>,
    pub total_bookmarks: u32,
    pub total_view: u32,
    pub is_ai_generated: bool,
    pub is_bookmarked: bool,
    pub create_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageUrls {
    pub square_medium: String,
    pub medium: String,
    pub large: String,
    pub original: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub name: String,
    pub translated_name: Option<String>,
}

/// Image resolution tier corresponding to Pixiv's URL variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SizeTier {
    SquareMedium,
    Medium,
    Large,
    Original,
}

impl SizeTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SquareMedium => "square_medium",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::Original => "original",
        }
    }
}

impl fmt::Display for SizeTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for SizeTier {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "square_medium" => Ok(Self::SquareMedium),
            "medium" => Ok(Self::Medium),
            "large" => Ok(Self::Large),
            "original" => Ok(Self::Original),
            other => Err(format!("unknown size tier: {other}")),
        }
    }
}

/// Canonical cache key identifying an image asset in L1 and L2 caches.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub illust_id: u64,
    pub page_index: u32,
    pub size_tier: SizeTier,
}

impl CacheKey {
    pub fn new(illust_id: u64, page_index: u32, size_tier: SizeTier) -> Self {
        Self {
            illust_id,
            page_index,
            size_tier,
        }
    }

    /// Returns the deterministic string key used in L1 and L2 SQLite index.
    pub fn as_storage_key(&self) -> String {
        format!(
            "{}_p{}_{}",
            self.illust_id,
            self.page_index,
            self.size_tier.as_str()
        )
    }
}

/// Cached image payload shared across L1, L2, singleflight, and the pximg:// protocol.
#[derive(Debug, Clone)]
pub struct CachedImage {
    pub bytes: bytes::Bytes,
    pub content_type: String,
}
