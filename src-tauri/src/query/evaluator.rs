use serde::{Deserialize, Serialize};

use crate::models::Artwork;
use crate::query::parser::QueryNode;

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
    if !matches_local_filters(artwork, filters) {
        return false;
    }
    eval_node(node, artwork, filters.exact_tag_match)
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

fn eval_node(node: &QueryNode, artwork: &Artwork, exact: bool) -> bool {
    match node {
        QueryNode::MatchAll => true,
        QueryNode::Tag(term) => artwork_matches_term(artwork, term, exact),
        QueryNode::Not(inner) => !eval_node(inner, artwork, exact),
        QueryNode::And(children) => children.iter().all(|c| eval_node(c, artwork, exact)),
        QueryNode::Or(children) => children.iter().any(|c| eval_node(c, artwork, exact)),
    }
}

fn artwork_matches_term(artwork: &Artwork, term: &str, exact: bool) -> bool {
    let needle = term.to_ascii_lowercase();

    // Virtual tag support for AI-generated works
    if needle == "ai_generated" || needle == "ai-generated" {
        if artwork.is_ai_generated {
            return true;
        }
    }

    artwork.tags.iter().any(|tag| {
        let name_lower = tag.name.to_ascii_lowercase();
        let trans_lower = tag
            .translated_name
            .as_deref()
            .map(str::to_ascii_lowercase);

        if exact {
            name_lower == needle || trans_lower.as_deref() == Some(needle.as_str())
        } else {
            name_lower.contains(&needle)
                || trans_lower
                    .as_deref()
                    .is_some_and(|t| t.contains(&needle))
        }
    })
}
