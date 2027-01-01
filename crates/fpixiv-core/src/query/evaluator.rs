use serde::{Deserialize, Serialize};

use crate::models::{Artwork, Tag};
use crate::query::parser::QueryNode;

/// Lean metadata-only projection for fast IPC filtering without serializing URLs/titles.
#[derive(Debug, Clone, Deserialize)]
pub struct ArtworkFilterMeta {
    pub id: u64,
    pub tags: Vec<Tag>,
    pub width: u32,
    pub height: u32,
    pub page_count: u32,
    pub total_bookmarks: u32,
    pub is_ai_generated: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PageFilter {
    #[default]
    All,
    SinglePage,
    MultiPage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AspectFilter {
    #[default]
    All,
    Portrait,
    Landscape,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SafetyFilter {
    #[default]
    All,
    SafeOnly,
    R18Only,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalFilters {
    #[serde(default)]
    pub hide_ai: bool,
    #[serde(default)]
    pub min_bookmarks: Option<u32>,
    #[serde(default)]
    pub page_filter: PageFilter,
    #[serde(default)]
    pub aspect_ratio: AspectFilter,
    #[serde(default)]
    pub safety: SafetyFilter,
    #[serde(default)]
    pub exact_tag_match: bool,
}

/// Evaluates both `LocalFilters` and the boolean `QueryNode` AST against an `Artwork`.
pub fn evaluate_artwork(node: &QueryNode, artwork: &Artwork, filters: &LocalFilters) -> bool {
    evaluate_meta(
        node,
        &artwork.tags,
        artwork.width,
        artwork.height,
        artwork.page_count,
        artwork.total_bookmarks,
        artwork.is_ai_generated,
        filters,
    )
}

pub fn evaluate_meta_item(
    node: &QueryNode,
    meta: &ArtworkFilterMeta,
    filters: &LocalFilters,
) -> bool {
    evaluate_meta(
        node,
        &meta.tags,
        meta.width,
        meta.height,
        meta.page_count,
        meta.total_bookmarks,
        meta.is_ai_generated,
        filters,
    )
}

#[allow(clippy::too_many_arguments)]
fn evaluate_meta(
    node: &QueryNode,
    tags: &[Tag],
    width: u32,
    height: u32,
    page_count: u32,
    total_bookmarks: u32,
    is_ai_generated: bool,
    filters: &LocalFilters,
) -> bool {
    if filters.hide_ai && is_ai_generated {
        return false;
    }
    if let Some(min) = filters.min_bookmarks {
        if total_bookmarks < min {
            return false;
        }
    }
    match filters.page_filter {
        PageFilter::All => {}
        PageFilter::SinglePage => {
            if page_count != 1 {
                return false;
            }
        }
        PageFilter::MultiPage => {
            if page_count <= 1 {
                return false;
            }
        }
    }
    match filters.aspect_ratio {
        AspectFilter::All => {}
        AspectFilter::Portrait => {
            if height <= width {
                return false;
            }
        }
        AspectFilter::Landscape => {
            if width <= height {
                return false;
            }
        }
        AspectFilter::Square => {
            if width != height {
                return false;
            }
        }
    }
    let has_r18 = tags.iter().any(|t| {
        let lower = t.name.to_ascii_lowercase();
        lower == "r-18" || lower == "r-18g"
    });
    match filters.safety {
        SafetyFilter::All => {}
        SafetyFilter::SafeOnly => {
            if has_r18 {
                return false;
            }
        }
        SafetyFilter::R18Only => {
            if !has_r18 {
                return false;
            }
        }
    }

    eval_node_tags(node, tags, is_ai_generated, filters.exact_tag_match)
}

fn eval_node_tags(node: &QueryNode, tags: &[Tag], is_ai_generated: bool, exact: bool) -> bool {
    match node {
        QueryNode::MatchAll => true,
        QueryNode::Tag(term) => tags_match_term(tags, is_ai_generated, term, exact),
        QueryNode::Not(inner) => !eval_node_tags(inner, tags, is_ai_generated, exact),
        QueryNode::And(children) => children
            .iter()
            .all(|c| eval_node_tags(c, tags, is_ai_generated, exact)),
        QueryNode::Or(children) => children
            .iter()
            .any(|c| eval_node_tags(c, tags, is_ai_generated, exact)),
    }
}

fn tags_match_term(tags: &[Tag], is_ai_generated: bool, term: &str, exact: bool) -> bool {
    let needle = term.to_ascii_lowercase();
    if (needle == "ai_generated" || needle == "ai-generated") && is_ai_generated {
        return true;
    }
    tags.iter().any(|tag| {
        let name_lower = tag.name.to_ascii_lowercase();
        let trans_lower = tag.translated_name.as_deref().map(str::to_ascii_lowercase);
        if exact {
            name_lower == needle || trans_lower.as_deref() == Some(needle.as_str())
        } else {
            name_lower.contains(&needle)
                || trans_lower.as_deref().is_some_and(|t| t.contains(&needle))
        }
    })
}

pub fn matches_local_filters(artwork: &Artwork, filters: &LocalFilters) -> bool {
    if filters.hide_ai && artwork.is_ai_generated {
        return false;
    }

    if let Some(min) = filters.min_bookmarks {
        if artwork.total_bookmarks < min {
            return false;
        }
    }

    match filters.page_filter {
        PageFilter::All => {}
        PageFilter::SinglePage => {
            if artwork.page_count != 1 {
                return false;
            }
        }
        PageFilter::MultiPage => {
            if artwork.page_count <= 1 {
                return false;
            }
        }
    }

    match filters.aspect_ratio {
        AspectFilter::All => {}
        AspectFilter::Portrait => {
            if artwork.height <= artwork.width {
                return false;
            }
        }
        AspectFilter::Landscape => {
            if artwork.width <= artwork.height {
                return false;
            }
        }
        AspectFilter::Square => {
            if artwork.width != artwork.height {
                return false;
            }
        }
    }

    match filters.safety {
        SafetyFilter::All => {}
        SafetyFilter::SafeOnly => {
            if is_r18(artwork) {
                return false;
            }
        }
        SafetyFilter::R18Only => {
            if !is_r18(artwork) {
                return false;
            }
        }
    }

    true
}

fn is_r18(artwork: &Artwork) -> bool {
    artwork.tags.iter().any(|t| {
        let lower = t.name.to_ascii_lowercase();
        lower == "r-18" || lower == "r-18g"
    })
}
