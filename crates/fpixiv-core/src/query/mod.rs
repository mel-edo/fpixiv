pub mod evaluator;
pub mod lexer;
pub mod parser;
pub mod presets;

pub use evaluator::{evaluate_artwork, evaluate_meta_item, ArtworkFilterMeta, LocalFilters};
pub use parser::{extract_server_terms, parse_query, QueryNode};
pub use presets::{QueryPreset, QueryPresetStore};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Artwork, PageUrls, Tag};
    use crate::query::evaluator::{AspectFilter, PageFilter, SafetyFilter};
    use tempfile::TempDir;

    fn sample_artwork(
        id: u64,
        tags: &[(&str, Option<&str>)],
        width: u32,
        height: u32,
        page_count: u32,
        bookmarks: u32,
        is_ai: bool,
    ) -> Artwork {
        Artwork {
            id,
            title: format!("Artwork {id}"),
            user_id: 1,
            user_name: "Artist".into(),
            tags: tags
                .iter()
                .map(|(n, t)| Tag {
                    name: (*n).to_owned(),
                    translated_name: t.map(str::to_owned),
                })
                .collect(),
            width,
            height,
            page_count,
            pages: vec![PageUrls {
                square_medium: String::new(),
                medium: String::new(),
                large: String::new(),
                original: String::new(),
            }],
            total_bookmarks: bookmarks,
            total_view: 1000,
            is_ai_generated: is_ai,
            is_bookmarked: false,
            is_ugoira: false,
            create_date: "2026-01-01T00:00:00+09:00".into(),
        }
    }

    #[test]
    fn parses_boolean_precedence_and_server_terms() {
        let ast = parse_query("landscape (cat OR fox) -ai_generated -\"monochrome sketch\"").unwrap();
        let server = extract_server_terms(&ast);
        assert_eq!(server, "landscape (cat OR fox)");

        let match_art = sample_artwork(
            1,
            &[("landscape", None), ("fox_girl", Some("fox"))],
            1920,
            1080,
            1,
            500,
            false,
        );
        let ai_art = sample_artwork(
            2,
            &[("landscape", None), ("cat", None)],
            1920,
            1080,
            1,
            500,
            true,
        );
        let filters = LocalFilters::default();
        assert!(evaluate_artwork(&ast, &match_art, &filters));
        assert!(!evaluate_artwork(&ast, &ai_art, &filters));
    }

    #[test]
    fn parses_case_insensitive_operators_with_cjk_tags() {
        let ast = parse_query("(夜蘭 or 申鶴 ) and 行秋").unwrap();
        assert_eq!(extract_server_terms(&ast), "(夜蘭 OR 申鶴) 行秋");

        let yelan_xingqiu = sample_artwork(1, &[("夜蘭", None), ("行秋", None)], 800, 1200, 1, 10, false);
        let shenhe_xingqiu = sample_artwork(2, &[("申鶴", None), ("行秋", None)], 800, 1200, 1, 10, false);
        let yelan_only = sample_artwork(3, &[("夜蘭", None)], 800, 1200, 1, 10, false);

        let filters = LocalFilters::default();
        assert!(evaluate_artwork(&ast, &yelan_xingqiu, &filters));
        assert!(evaluate_artwork(&ast, &shenhe_xingqiu, &filters));
        assert!(!evaluate_artwork(&ast, &yelan_only, &filters));
    }

    #[test]
    fn exact_vs_partial_tag_matching() {
        let ast = parse_query("cat").unwrap();
        let art = sample_artwork(1, &[("cat_ears", None)], 800, 800, 1, 10, false);

        let partial = LocalFilters::default();
        assert!(evaluate_artwork(&ast, &art, &partial));

        let exact = LocalFilters {
            exact_tag_match: true,
            ..Default::default()
        };
        assert!(!evaluate_artwork(&ast, &art, &exact));
    }

    #[test]
    fn local_filters_apply_without_api_calls() {
        let ast = parse_query("").unwrap();
        let portrait_multi = sample_artwork(1, &[("R-18", None)], 800, 1200, 5, 100, false);
        let landscape_single = sample_artwork(2, &[("scenery", None)], 1600, 900, 1, 50, true);

        let filters = LocalFilters {
            hide_ai: true,
            min_bookmarks: Some(80),
            page_filter: PageFilter::MultiPage,
            aspect_ratio: AspectFilter::Portrait,
            safety: SafetyFilter::R18Only,
            exact_tag_match: false,
        };

        assert!(evaluate_artwork(&ast, &portrait_multi, &filters));
        assert!(!evaluate_artwork(&ast, &landscape_single, &filters));
    }

    #[test]
    fn rejects_malformed_queries() {
        assert!(parse_query("(cat OR fox").is_err());
        assert!(parse_query("()").is_err());
        assert!(parse_query("\"unterminated").is_err());
        assert!(parse_query("cat -").is_err());
    }

    #[test]
    fn sqlite_preset_persistence_roundtrip() {
        let dir = TempDir::new().unwrap();
        let store = QueryPresetStore::open(&dir.path().join("queries.sqlite")).unwrap();

        let saved = store.save("Scenic", "landscape -ai_generated").unwrap();
        assert_eq!(saved.name, "Scenic");

        let list = store.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].query_text, "landscape -ai_generated");

        store.delete(saved.id).unwrap();
        assert!(store.list().unwrap().is_empty());

        store.save_alias("Citlali", "シトラリ").unwrap();
        assert_eq!(
            store.lookup_alias("citlali").unwrap().as_deref(),
            Some("シトラリ")
        );
    }
}
