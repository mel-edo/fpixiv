use std::time::Instant;

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use fpixiv_core::models::SearchSort;
use fpixiv_core::query::evaluator::{AspectFilter, PageFilter, SafetyFilter};

use crate::controller::Controller;
use crate::state::{FeedMode, RecentSearch, UiState};
use crate::theme::{
    BG_BASE, BG_SURFACE, BORDER, BORDER_LIGHT, INDIGO_300, SKY_400, SKY_500, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};

pub fn render_tag_builder(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    state: &mut UiState,
    ctrl: &Controller,
) {
    let mut submit_search = false;
    let ac_total = (if state.ac_alias.is_some() { 1 } else { 0 })
        + state.ac_suggestions.len()
        + state.ac_related.len();
    let ac_visible = state.ac_open && ac_total > 0;
    let recent_visible = !ac_visible
        && state.query_focused
        && state.query_text.trim().is_empty()
        && !state.recent_searches.is_empty();

    let mut ac_pick_idx: Option<usize> = None;
    let mut recent_pick_idx: Option<usize> = None;
    let mut recent_del_idx: Option<usize> = None;
    let mut esc_blur = false;

    if state.query_focused {
        ctx.input_mut(|i| {
            if ac_visible {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    state.ac_idx = if state.ac_idx + 1 >= ac_total as i32 {
                        0
                    } else {
                        state.ac_idx + 1
                    };
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    state.ac_idx = if state.ac_idx <= 0 {
                        ac_total as i32 - 1
                    } else {
                        state.ac_idx - 1
                    };
                } else if state.ac_idx >= 0 && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                {
                    ac_pick_idx = Some(state.ac_idx as usize);
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    state.ac_open = false;
                }
            } else if recent_visible {
                let r_len = state.recent_searches.len() as i32;
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    state.recent_idx = if state.recent_idx + 1 >= r_len {
                        0
                    } else {
                        state.recent_idx + 1
                    };
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    state.recent_idx = if state.recent_idx <= 0 {
                        r_len - 1
                    } else {
                        state.recent_idx - 1
                    };
                } else if state.recent_idx >= 0
                    && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                {
                    recent_pick_idx = Some(state.recent_idx as usize);
                } else if state.recent_idx >= 0
                    && i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                {
                    recent_del_idx = Some(state.recent_idx as usize);
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    esc_blur = true;
                }
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                esc_blur = true;
            }
        });
    }

    if let Some(idx) = ac_pick_idx {
        if let Some(tag_name) = ac_tag_at(state, idx) {
            replace_trailing_token(&mut state.query_text, &tag_name);
            state.ac_open = false;
            state.ac_idx = -1;
            state.query_focus_requested = true;
            state.query_changed_at = Some(Instant::now());
            state.filter_dirty_at = Some(Instant::now());
        }
    }
    if let Some(idx) = recent_del_idx {
        if idx < state.recent_searches.len() {
            state.recent_searches.remove(idx);
            ctrl.save_recent_searches(state);
            if state.recent_searches.is_empty() {
                state.recent_idx = -1;
            } else if state.recent_idx >= state.recent_searches.len() as i32 {
                state.recent_idx = state.recent_searches.len() as i32 - 1;
            }
        }
    }
    if let Some(idx) = recent_pick_idx {
        if let Some(item) = state.recent_searches.get(idx).cloned() {
            state.query_text = item.query;
            state.recent_idx = -1;
            submit_search = true;
        }
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        let input_w = (ui.available_width() - 250.0).max(200.0);
        let edit_id = egui::Id::new("main_search_input");

        let frame_resp = egui::Frame::none()
            .fill(BG_BASE)
            .stroke(Stroke::new(
                1.0,
                if state.query_focused {
                    SKY_500
                } else {
                    BORDER_LIGHT
                },
            ))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.set_width((input_w - 20.0).max(160.0));
                ui.add(
                    egui::TextEdit::singleline(&mut state.query_text)
                        .id(edit_id)
                        .frame(false)
                        .desired_width(f32::INFINITY)
                        .hint_text("Search tags: landscape (cat OR fox) -ai_generated  [/ or Ctrl+K]"),
                )
            });

        let resp = frame_resp.inner;
        let anchor_rect = frame_resp.response.rect;

        if state.query_focus_requested {
            state.query_focus_requested = false;
            resp.request_focus();
        }
        if esc_blur {
            resp.surrender_focus();
        }
        state.query_focused = resp.has_focus();

        if resp.changed() {
            state.recent_idx = -1;
            state.query_changed_at = Some(Instant::now());
            state.filter_dirty_at = Some(Instant::now());
            if state.query_text.trim().is_empty() && state.feed_mode == FeedMode::Search {
                state.last_submitted_query.clear();
                state.ac_open = false;
                ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
            } else if let Some(last_token) = current_trailing_token(&state.query_text) {
                ctrl.trigger_autocomplete(state, &last_token, false);
            } else {
                state.ac_open = false;
            }
        }

        if resp.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit_search = true;
            state.ac_open = false;
        }

        if !state.raw_artworks.is_empty()
            && (!state.query_text.trim().is_empty() || state.active_filter_count() > 0)
        {
            ui.label(
                RichText::new(format!(
                    "{}/{}",
                    state.filtered_artworks.len(),
                    state.raw_artworks.len()
                ))
                .monospace()
                .size(11.0)
                .color(TEXT_MUTED),
            );
        }

        if ui
            .add(
                egui::Button::new(RichText::new("Search").size(12.0).color(Color32::WHITE))
                    .fill(SKY_500)
                    .rounding(Rounding::same(6.0))
                    .min_size(Vec2::new(64.0, 28.0)),
            )
            .clicked()
        {
            submit_search = true;
            state.ac_open = false;
        }

        let f_count = state.active_filter_count();
        let filter_label = if f_count > 0 {
            format!("Filters ({f_count})")
        } else {
            "Filters".to_owned()
        };
        if ui
            .add(
                egui::Button::new(
                    RichText::new(filter_label).size(12.0).color(
                        if state.filters_open || f_count > 0 {
                            SKY_400
                        } else {
                            TEXT_PRIMARY
                        },
                    ),
                )
                .fill(BG_SURFACE)
                .stroke(Stroke::new(
                    1.0,
                    if state.filters_open || f_count > 0 {
                        SKY_500
                    } else {
                        BORDER
                    },
                ))
                .rounding(Rounding::same(6.0))
                .min_size(Vec2::new(68.0, 28.0)),
            )
            .clicked()
        {
            state.filters_open = !state.filters_open;
        }

        // Autocomplete + Related popup with full-width row highlight and right-aligned English translations
        if ac_visible {
            let popup_pos = anchor_rect.left_bottom() + Vec2::new(0.0, 4.0);
            let popup_w = anchor_rect.width().clamp(340.0, 500.0);
            egui::Area::new(egui::Id::new("search_ac_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER_LIGHT))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.set_width(popup_w);
                            let mut row_i = 0i32;

                            if let Some(ref alias) = state.ac_alias.clone() {
                                let selected = state.ac_idx == row_i;
                                if draw_ac_row(
                                    ui,
                                    popup_w,
                                    selected,
                                    &format!("Alias -> #{alias}"),
                                    None,
                                    SKY_400,
                                    ("ac_alias", row_i),
                                ) {
                                    replace_trailing_token(&mut state.query_text, alias);
                                    state.ac_open = false;
                                    state.query_focus_requested = true;
                                }
                                row_i += 1;
                            }

                            for tag in state.ac_suggestions.clone() {
                                let selected = state.ac_idx == row_i;
                                if draw_ac_row(
                                    ui,
                                    popup_w,
                                    selected,
                                    &format!("#{}", tag.name),
                                    tag.translated_name.as_deref(),
                                    SKY_400,
                                    ("ac_tag", row_i),
                                ) {
                                    replace_trailing_token(&mut state.query_text, &tag.name);
                                    state.ac_open = false;
                                    state.query_focus_requested = true;
                                }
                                row_i += 1;
                            }

                            if !state.ac_related.is_empty() {
                                ui.add_space(3.0);
                                ui.separator();
                                ui.label(RichText::new("RELATED").size(10.0).color(TEXT_MUTED));
                                for rel in state.ac_related.clone() {
                                    let selected = state.ac_idx == row_i;
                                    if draw_ac_row(
                                        ui,
                                        popup_w,
                                        selected,
                                        &format!("#{}", rel.name),
                                        rel.translated_name.as_deref(),
                                        INDIGO_300,
                                        ("ac_rel", row_i),
                                    ) {
                                        replace_trailing_token(&mut state.query_text, &rel.name);
                                        state.ac_open = false;
                                        state.query_focus_requested = true;
                                    }
                                    row_i += 1;
                                }
                            }
                        });
                });
        } else if recent_visible {
            let popup_pos = anchor_rect.left_bottom() + Vec2::new(0.0, 4.0);
            let popup_w = anchor_rect.width().clamp(320.0, 460.0);
            egui::Area::new(egui::Id::new("recent_searches_popup"))
                .order(egui::Order::Foreground)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER_LIGHT))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.set_width(popup_w);
                            ui.label(
                                RichText::new("RECENT SEARCHES (↑↓ Enter · Del to remove)")
                                    .size(10.0)
                                    .color(TEXT_MUTED),
                            );
                            let mut remove_idx = None;
                            let mut pick_query = None;
                            for (idx, item) in state.recent_searches.iter().enumerate() {
                                let selected = state.recent_idx == idx as i32;
                                let text = item.display.as_deref().unwrap_or(&item.query);
                                let (row_rect, row_resp) = ui.allocate_exact_size(
                                    Vec2::new(popup_w, 26.0),
                                    Sense::click(),
                                );
                                if selected || row_resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        Rounding::same(5.0),
                                        Color32::from_rgba_unmultiplied(14, 165, 233, 45),
                                    );
                                }
                                ui.painter().text(
                                    Pos2::new(row_rect.min.x + 8.0, row_rect.center().y),
                                    Align2::LEFT_CENTER,
                                    text,
                                    FontId::proportional(12.0),
                                    TEXT_PRIMARY,
                                );
                                let del_rect = Rect::from_center_size(
                                    Pos2::new(row_rect.max.x - 14.0, row_rect.center().y),
                                    Vec2::splat(20.0),
                                );
                                let del_resp = ui.interact(
                                    del_rect,
                                    ui.id().with(("recent_del", idx)),
                                    Sense::click(),
                                );
                                ui.painter().text(
                                    del_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "×",
                                    FontId::proportional(13.0),
                                    if del_resp.hovered() {
                                        Color32::WHITE
                                    } else {
                                        TEXT_MUTED
                                    },
                                );
                                if del_resp.clicked() {
                                    remove_idx = Some(idx);
                                } else if row_resp.clicked() {
                                    pick_query = Some(item.query.clone());
                                }
                            }
                            if let Some(i) = remove_idx {
                                state.recent_searches.remove(i);
                                ctrl.save_recent_searches(state);
                            }
                            if let Some(q) = pick_query {
                                state.query_text = q;
                                submit_search = true;
                            }
                        });
                });
        }
    });

    // Debounced local filter re-evaluation (180ms) & auto-search (1100ms)
    if let Some(dirty_at) = state.filter_dirty_at {
        if dirty_at.elapsed().as_millis() >= 180 {
            state.filter_dirty_at = None;
            state.recompute_filtered();
        } else {
            ctx.request_repaint();
        }
    }
    if let Some(changed_at) = state.query_changed_at {
        if changed_at.elapsed().as_millis() >= 1100 {
            state.query_changed_at = None;
            if state.query_text.trim().is_empty() {
                if state.feed_mode == FeedMode::Search {
                    state.last_submitted_query.clear();
                    ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
                }
            } else if state.query_text != state.last_submitted_query
                && fpixiv_core::query::parse_query(&state.query_text).is_ok()
            {
                state.last_submitted_query = state.query_text.clone();
                ctrl.load_feed(state, Some(FeedMode::Search), true, false);
            }
        } else {
            ctx.request_repaint();
        }
    }

    if submit_search {
        state.query_changed_at = None;
        let trimmed = state.query_text.trim().to_owned();
        if trimmed.is_empty() {
            state.last_submitted_query.clear();
            ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
        } else {
            state.last_submitted_query = state.query_text.clone();
            let display = build_recent_display(state, &trimmed);
            state.recent_searches.retain(|r| r.query != trimmed);
            state.recent_searches.insert(
                0,
                RecentSearch {
                    query: trimmed,
                    display,
                },
            );
            state.recent_searches.truncate(12);
            ctrl.save_recent_searches(state);
            ctrl.load_feed(state, Some(FeedMode::Search), true, true);
        }
    }

    // Collapsible Local Filters Bar (no presets)
    if state.filters_open {
        ui.add_space(4.0);
        egui::Frame::none()
            .fill(BG_BASE)
            .stroke(Stroke::new(1.0, BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let mut changed = false;
                    changed |= ui
                        .checkbox(&mut state.local_filters.hide_ai, "Hide AI")
                        .changed();
                    changed |= ui
                        .checkbox(&mut state.local_filters.exact_tag_match, "Exact Tag")
                        .changed();

                    egui::ComboBox::from_id_salt("safety_filter")
                        .selected_text(format!("Safety: {:?}", state.local_filters.safety))
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.safety,
                                    SafetyFilter::All,
                                    "All",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.safety,
                                    SafetyFilter::SafeOnly,
                                    "Safe Only",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.safety,
                                    SafetyFilter::R18Only,
                                    "R-18 Only",
                                )
                                .changed();
                        });

                    egui::ComboBox::from_id_salt("aspect_filter")
                        .selected_text(format!("Aspect: {:?}", state.local_filters.aspect_ratio))
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.aspect_ratio,
                                    AspectFilter::All,
                                    "All",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.aspect_ratio,
                                    AspectFilter::Portrait,
                                    "Portrait",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.aspect_ratio,
                                    AspectFilter::Landscape,
                                    "Landscape",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.aspect_ratio,
                                    AspectFilter::Square,
                                    "Square",
                                )
                                .changed();
                        });

                    egui::ComboBox::from_id_salt("page_filter")
                        .selected_text(format!("Pages: {:?}", state.local_filters.page_filter))
                        .show_ui(ui, |ui| {
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.page_filter,
                                    PageFilter::All,
                                    "All",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.page_filter,
                                    PageFilter::SinglePage,
                                    "Single",
                                )
                                .changed();
                            changed |= ui
                                .selectable_value(
                                    &mut state.local_filters.page_filter,
                                    PageFilter::MultiPage,
                                    "Multi",
                                )
                                .changed();
                        });

                    let mut sort_changed = false;
                    egui::ComboBox::from_id_salt("sort_mode")
                        .selected_text(match state.sort_mode {
                            SearchSort::DateDesc => "Sort: Newest",
                            SearchSort::DateAsc => "Sort: Oldest",
                            SearchSort::PopularDesc => "Sort: Popular",
                        })
                        .show_ui(ui, |ui| {
                            sort_changed |= ui
                                .selectable_value(
                                    &mut state.sort_mode,
                                    SearchSort::DateDesc,
                                    "Newest",
                                )
                                .changed();
                            sort_changed |= ui
                                .selectable_value(
                                    &mut state.sort_mode,
                                    SearchSort::DateAsc,
                                    "Oldest",
                                )
                                .changed();
                            sort_changed |= ui
                                .selectable_value(
                                    &mut state.sort_mode,
                                    SearchSort::PopularDesc,
                                    "Popular",
                                )
                                .changed();
                        });

                    if changed || sort_changed {
                        state.auto_paginate_count = 0;
                        ctrl.save_local_filters(state);
                        state.recompute_filtered();
                        if sort_changed && state.feed_mode == FeedMode::Search {
                            ctrl.load_feed(state, Some(FeedMode::Search), true, false);
                        }
                    }
                });
            });
    }
}

fn draw_ac_row(
    ui: &mut egui::Ui,
    width: f32,
    selected: bool,
    left_label: &str,
    right_label: Option<&str>,
    left_color: Color32,
    id_salt: (&str, i32),
) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());
    if selected || resp.hovered() {
        ui.painter().rect_filled(
            rect,
            Rounding::same(5.0),
            Color32::from_rgba_unmultiplied(14, 165, 233, 50),
        );
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        Pos2::new(rect.min.x + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        left_label,
        FontId::proportional(12.0),
        left_color,
    );
    if let Some(tr) = right_label {
        ui.painter().text(
            Pos2::new(rect.max.x - 8.0, rect.center().y),
            Align2::RIGHT_CENTER,
            tr,
            FontId::proportional(11.5),
            TEXT_SECONDARY,
        );
    }
    let _ = id_salt;
    resp.clicked()
}

fn ac_tag_at(state: &UiState, mut idx: usize) -> Option<String> {
    if let Some(ref alias) = state.ac_alias {
        if idx == 0 {
            return Some(alias.clone());
        }
        idx -= 1;
    }
    if idx < state.ac_suggestions.len() {
        return Some(state.ac_suggestions[idx].name.clone());
    }
    idx -= state.ac_suggestions.len();
    state.ac_related.get(idx).map(|t| t.name.clone())
}

fn build_recent_display(state: &UiState, query: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut any_translated = false;
    for tok in query.split_whitespace() {
        let clean = tok.trim_matches(|c| c == '(' || c == ')' || c == '-');
        if let Some(tr) = state
            .ac_suggestions
            .iter()
            .chain(state.ac_related.iter())
            .find(|t| t.name.eq_ignore_ascii_case(clean))
            .and_then(|t| t.translated_name.as_deref())
        {
            parts.push(format!("{tok} ({tr})"));
            any_translated = true;
        } else {
            parts.push(tok.to_owned());
        }
    }
    any_translated.then(|| parts.join(" "))
}

fn current_trailing_token(query: &str) -> Option<String> {
    if query.ends_with(' ') || query.trim().is_empty() {
        return None;
    }
    let last = query.split_whitespace().last()?;
    let clean = last.trim_start_matches(['(', '-']).trim_end_matches(')');
    let upper = clean.to_ascii_uppercase();
    if clean.is_empty() || upper == "AND" || upper == "OR" || upper == "NOT" {
        return None;
    }
    Some(clean.to_owned())
}

fn replace_trailing_token(query: &mut String, replacement: &str) {
    let formatted = if replacement.contains(' ') {
        format!("\"{replacement}\"")
    } else {
        replacement.to_owned()
    };
    if let Some(pos) = query.rfind(char::is_whitespace) {
        let prefix = &query[..=pos];
        let tail = &query[pos + 1..];
        let lead: String = tail.chars().take_while(|c| *c == '(' || *c == '-').collect();
        *query = format!("{prefix}{lead}{formatted} ");
    } else {
        let lead: String = query.chars().take_while(|c| *c == '(' || *c == '-').collect();
        *query = format!("{lead}{formatted} ");
    }
}
