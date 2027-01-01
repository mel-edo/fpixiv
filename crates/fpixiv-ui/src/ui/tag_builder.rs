use std::time::Instant;

use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use fpixiv_core::models::SearchSort;
use fpixiv_core::query::evaluator::{AspectFilter, PageFilter, SafetyFilter};

use crate::controller::Controller;
use crate::state::{FeedMode, RecentSearch, UiState};
use crate::theme::{
    BG_BASE, BG_SURFACE, BORDER_LIGHT, INDIGO_300, ROSE_500, SKY_400, SKY_500, TEXT_MUTED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::icons::{paint_close_x, paint_split_row};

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
        && !state.recent_searches.is_empty();

    let mut ac_pick_idx: Option<usize> = None;
    let mut recent_pick_idx: Option<usize> = None;
    let mut recent_del_idx: Option<usize> = None;
    let mut esc_blur = false;
    let mut ctrl_backspace = false;

    if state.query_focused {
        ctx.input_mut(|i| {
            if i.modifiers.ctrl && i.key_pressed(egui::Key::Backspace) {
                i.consume_key(egui::Modifiers::CTRL, egui::Key::Backspace);
                ctrl_backspace = true;
            }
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

    let edit_id = egui::Id::new("main_search_input");

    if ctrl_backspace {
        let cursor_chars = egui::TextEdit::load_state(ctx, edit_id)
            .and_then(|s| s.cursor.char_range())
            .map(|r| r.primary.index)
            .unwrap_or_else(|| state.query_text.chars().count());
        let new_cursor = delete_tag_before_cursor(&mut state.query_text, cursor_chars);
        state.query_focus_requested = true;
        state.query_select_all_requested = false;
        state.query_cursor_requested = Some(new_cursor);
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

    if let Some(idx) = ac_pick_idx {
        if let Some(tag_name) = ac_tag_at(state, idx) {
            replace_trailing_token(&mut state.query_text, &tag_name);
            state.ac_open = false;
            state.ac_idx = -1;
            state.query_focus_requested = true;
            state.query_select_all_requested = false;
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
            esc_blur = true;
        }
    }

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let total_w = ui.available_width();
        let has_count = !state.raw_artworks.is_empty()
            && (!state.query_text.trim().is_empty() || state.active_filter_count() > 0);
        let filters_w = 556.0 + if state.active_filter_count() > 0 { 56.0 } else { 0.0 };
        let input_w = (total_w - filters_w - 64.0 - 28.0).max(160.0);

        let has_query = !state.query_text.is_empty();
        let count_text = has_count.then(|| {
            format!(
                "{}/{}",
                state.filtered_artworks.len(),
                state.raw_artworks.len()
            )
        });
        let right_reserve =
            if has_count { 56.0 } else { 0.0 } + if has_query { 24.0 } else { 0.0 };
        let text_w = (input_w - 20.0 - right_reserve).max(120.0);

        let box_inner_w = (input_w - 20.0).max(160.0);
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
                ui.set_min_width(box_inner_w);
                ui.set_max_width(box_inner_w);
                egui::ScrollArea::horizontal()
                    .id_salt("main_search_scroll")
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .max_width(text_w)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut state.query_text)
                                .id(edit_id)
                                .frame(false)
                                .clip_text(true)
                                .desired_width(text_w)
                                .hint_text("Search tags: landscape (cat OR fox) -ai_generated  [/ or Ctrl+K]"),
                        )
                    })
                    .inner
            });

        let resp = frame_resp.inner;
        let anchor_rect = frame_resp.response.rect;
        let mut right_x = anchor_rect.max.x - 10.0;
        if let Some(ref cnt) = count_text {
            let g = ui.painter().text(
                Pos2::new(right_x, anchor_rect.center().y),
                Align2::RIGHT_CENTER,
                cnt,
                FontId::monospace(11.0),
                TEXT_MUTED,
            );
            right_x -= g.width() + 8.0;
        }
        if has_query {
            let x_center = Pos2::new(right_x - 8.0, anchor_rect.center().y);
            let x_rect = Rect::from_center_size(x_center, Vec2::splat(18.0));
            let x_resp = ui.interact(x_rect, ui.id().with("search_clear_x"), Sense::click());
            ui.painter().circle_filled(
                x_center,
                8.5,
                if x_resp.hovered() {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                } else {
                    Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                },
            );
            paint_close_x(
                ui.painter(),
                x_center,
                3.2,
                if x_resp.hovered() {
                    Color32::WHITE
                } else {
                    TEXT_SECONDARY
                },
            );
            if x_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if x_resp.on_hover_text("Clear search").clicked() {
                state.query_text.clear();
                state.query_changed_at = None;
                state.filter_dirty_at = None;
                state.ac_open = false;
                state.ac_idx = -1;
                state.query_error = None;
                state.query_focused = false;
                resp.surrender_focus();
                if state.feed_mode == FeedMode::Search || !state.last_submitted_query.is_empty() {
                    state.last_submitted_query.clear();
                    ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
                } else {
                    state.recompute_filtered();
                }
            }
        }

        if state.query_focus_requested {
            let select_all = state.query_select_all_requested;
            let cursor_override = state.query_cursor_requested.take();
            state.query_focus_requested = false;
            state.query_select_all_requested = false;
            resp.request_focus();
            if let Some(mut te_state) = egui::TextEdit::load_state(ctx, resp.id) {
                let len = state.query_text.chars().count();
                let range = if select_all {
                    egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(len),
                    )
                } else {
                    let pos = cursor_override.unwrap_or(len).min(len);
                    egui::text::CCursorRange::one(egui::text::CCursor::new(pos))
                };
                te_state.cursor.set_char_range(Some(range));
                te_state.store(ctx, resp.id);
            }
        }
        if esc_blur {
            resp.surrender_focus();
        }
        let prev_focused = state.query_focused;
        state.query_focused = resp.has_focus();
        if state.query_focused && !prev_focused {
            state.ac_open = false;
            state.recent_idx = -1;
            ctx.request_repaint();
        } else if prev_focused && !state.query_focused {
            let trimmed = state.query_text.trim().to_owned();
            if !trimmed.is_empty() && fpixiv_core::query::parse_query(&trimmed).is_ok() {
                record_recent_search(state, ctrl, &trimmed);
            }
        }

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
            resp.surrender_focus();
            state.query_focused = false;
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

        // Right-aligned filters with comfortable spacing
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let mut changed = false;
            let mut sort_changed = false;

            egui::ComboBox::from_id_salt("sort_mode")
                .width(96.0)
                .selected_text(match state.sort_mode {
                    SearchSort::DateDesc => "Newest",
                    SearchSort::DateAsc => "Oldest",
                    SearchSort::PopularDesc => "Popular",
                })
                .show_ui(ui, |ui| {
                    sort_changed |= ui
                        .selectable_value(&mut state.sort_mode, SearchSort::DateDesc, "Newest")
                        .changed();
                    sort_changed |= ui
                        .selectable_value(&mut state.sort_mode, SearchSort::DateAsc, "Oldest")
                        .changed();
                    sort_changed |= ui
                        .selectable_value(&mut state.sort_mode, SearchSort::PopularDesc, "Popular")
                        .changed();
                });

            egui::ComboBox::from_id_salt("page_filter")
                .width(92.0)
                .selected_text(match state.local_filters.page_filter {
                    PageFilter::All => "Pages: All",
                    PageFilter::SinglePage => "Single",
                    PageFilter::MultiPage => "Multi",
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut state.local_filters.page_filter, PageFilter::All, "All")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.page_filter, PageFilter::SinglePage, "Single")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.page_filter, PageFilter::MultiPage, "Multi")
                        .changed();
                });

            egui::ComboBox::from_id_salt("aspect_filter")
                .width(100.0)
                .selected_text(match state.local_filters.aspect_ratio {
                    AspectFilter::All => "Aspect: All",
                    AspectFilter::Portrait => "Portrait",
                    AspectFilter::Landscape => "Landscape",
                    AspectFilter::Square => "Square",
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut state.local_filters.aspect_ratio, AspectFilter::All, "All")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.aspect_ratio, AspectFilter::Portrait, "Portrait")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.aspect_ratio, AspectFilter::Landscape, "Landscape")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.aspect_ratio, AspectFilter::Square, "Square")
                        .changed();
                });

            egui::ComboBox::from_id_salt("safety_filter")
                .width(96.0)
                .selected_text(match state.local_filters.safety {
                    SafetyFilter::All => "Safety: All",
                    SafetyFilter::SafeOnly => "Safe Only",
                    SafetyFilter::R18Only => "R-18 Only",
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut state.local_filters.safety, SafetyFilter::All, "All")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.safety, SafetyFilter::SafeOnly, "Safe Only")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut state.local_filters.safety, SafetyFilter::R18Only, "R-18 Only")
                        .changed();
                });

            changed |= solid_checkbox(ui, ctx, &mut state.local_filters.exact_tag_match, "Exact");
            changed |= solid_checkbox(ui, ctx, &mut state.local_filters.hide_ai, "Hide AI");

            if state.active_filter_count() > 0 {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Reset").size(11.0).color(ROSE_500))
                            .fill(Color32::from_rgba_unmultiplied(244, 63, 94, 22))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(244, 63, 94, 80)))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(44.0, 22.0)),
                    )
                    .on_hover_text("Reset all active filters")
                    .clicked()
                {
                    state.local_filters = Default::default();
                    changed = true;
                }
            }

            if changed || sort_changed {
                state.auto_paginate_count = 0;
                ctrl.save_local_filters(state);
                state.recompute_filtered();
                if sort_changed && state.feed_mode == FeedMode::Search {
                    ctrl.load_feed(state, Some(FeedMode::Search), true, false);
                }
            }
        });

        // Autocomplete + Related popup matching the exact width of the search bar
        if ac_visible {
            let popup_pos = Pos2::new(anchor_rect.min.x, anchor_rect.max.y + 6.0);
            let popup_w = (anchor_rect.width() - 12.0).max(220.0);
            let max_popup_h = (ctx.screen_rect().max.y - popup_pos.y - 20.0).clamp(140.0, 320.0);
            egui::Area::new(egui::Id::new("search_ac_popup"))
                .order(egui::Order::Foreground)
                .constrain(false)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER_LIGHT))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(6.0)
                        .show(ui, |ui| {
                            ui.set_width(popup_w);
                            egui::ScrollArea::vertical()
                                .id_salt("search_ac_scroll")
                                .max_height(max_popup_h)
                                .show(ui, |ui| {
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
                                            state.query_select_all_requested = false;
                                            state.query_changed_at = Some(Instant::now());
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
                                            state.query_select_all_requested = false;
                                            state.query_changed_at = Some(Instant::now());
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
                                                state.query_select_all_requested = false;
                                                state.query_changed_at = Some(Instant::now());
                                            }
                                            row_i += 1;
                                        }
                                    }
                                });
                        });
                });
        } else if recent_visible {
            let popup_pos = Pos2::new(anchor_rect.min.x, anchor_rect.max.y + 6.0);
            let popup_w = (anchor_rect.width() - 12.0).max(220.0);
            egui::Area::new(egui::Id::new("recent_searches_popup"))
                .order(egui::Order::Foreground)
                .constrain(false)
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
                                state.query_focused = false;
                                resp.surrender_focus();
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
        let expanded = ctrl.expand_query_aliases(&state.query_text);
        let trimmed = expanded.trim().to_owned();
        if trimmed.is_empty() {
            state.last_submitted_query.clear();
            ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
        } else {
            state.query_text = expanded;
            state.last_submitted_query = state.query_text.clone();
            record_recent_search(state, ctrl, &trimmed);
            ctrl.load_feed(state, Some(FeedMode::Search), true, true);
        }
    }
}

fn record_recent_search(state: &mut UiState, ctrl: &Controller, trimmed: &str) {
    let display = build_recent_display(state, trimmed);
    state.recent_searches.retain(|r| r.query != trimmed);
    state.recent_searches.insert(
        0,
        RecentSearch {
            query: trimmed.to_owned(),
            display,
        },
    );
    state.recent_searches.truncate(12);
    ctrl.save_recent_searches(state);
}

fn solid_checkbox(ui: &mut egui::Ui, ctx: &egui::Context, checked: &mut bool, label: &str) -> bool {
    let id = ui.id().with(("solid_cb", label));
    let anim = ctx.animate_bool(id, *checked);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), TEXT_PRIMARY);
    let total_w = 16.0 + 6.0 + galley.size().x;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(total_w, 24.0), Sense::click());

    let box_rect = Rect::from_center_size(
        Pos2::new(rect.min.x + 8.0, rect.center().y),
        Vec2::splat(15.0),
    );
    let border_col = if *checked || resp.hovered() {
        SKY_400
    } else {
        BORDER_LIGHT
    };
    ui.painter()
        .rect(box_rect, Rounding::same(4.0), BG_BASE, Stroke::new(1.5, border_col));

    if anim > 0.01 {
        let fill_rect = box_rect.shrink((1.0 - anim) * 4.5 + 1.5);
        let fill_col = Color32::from_rgba_unmultiplied(
            SKY_500.r(),
            SKY_500.g(),
            SKY_500.b(),
            (anim * 255.0).round() as u8,
        );
        ui.painter()
            .rect_filled(fill_rect, Rounding::same(2.5), fill_col);
    }

    let text_col = if *checked || resp.hovered() {
        Color32::WHITE
    } else {
        TEXT_PRIMARY
    };
    ui.painter().galley(
        Pos2::new(rect.min.x + 22.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_col,
    );

    if resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        *checked = !*checked;
        true
    } else {
        false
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
    paint_split_row(
        ui.painter(),
        rect,
        8.0,
        left_label,
        left_color,
        right_label,
        TEXT_SECONDARY,
        12.0,
    );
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
        let clean = tok.trim_matches(|c| c == '(' || c == ')' || c == '-' || c == '"');
        let tr = state
            .ac_suggestions
            .iter()
            .chain(state.ac_related.iter())
            .find(|t| t.name.eq_ignore_ascii_case(clean))
            .and_then(|t| t.translated_name.as_deref())
            .or_else(|| state.tag_translations.get(clean).map(String::as_str))
            .or_else(|| {
                state
                    .tag_translations
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(clean))
                    .map(|(_, v)| v.as_str())
            });
        if let Some(tr) = tr {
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
    let formatted =
        if replacement.contains(' ') || replacement.contains('(') || replacement.contains(')') {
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

fn delete_tag_before_cursor(query: &mut String, cursor_chars: usize) -> usize {
    let total_chars = query.chars().count();
    let clamped = cursor_chars.min(total_chars);
    let byte_split = query
        .char_indices()
        .nth(clamped)
        .map(|(i, _)| i)
        .unwrap_or(query.len());

    let before = &query[..byte_split];
    let after = &query[byte_split..];

    let trimmed = before.trim_end();
    let new_before = if trimmed.is_empty() {
        String::new()
    } else if trimmed.ends_with('"') {
        let without_end = &trimmed[..trimmed.len() - 1];
        if let Some(open_q) = without_end.rfind('"') {
            trimmed[..open_q].trim_end().to_owned()
        } else if let Some(pos) = trimmed.rfind(char::is_whitespace) {
            trimmed[..pos].trim_end().to_owned()
        } else {
            String::new()
        }
    } else if let Some(pos) = trimmed.rfind(char::is_whitespace) {
        trimmed[..pos].trim_end().to_owned()
    } else {
        String::new()
    };

    let after_trimmed = after.trim_start();
    let new_cursor = if !new_before.is_empty() && !after_trimmed.is_empty() {
        let c = new_before.chars().count() + 1;
        *query = format!("{new_before} {after_trimmed}");
        c
    } else if !new_before.is_empty() {
        let formatted = format!("{new_before} ");
        let c = formatted.chars().count();
        *query = formatted;
        c
    } else {
        *query = after_trimmed.to_owned();
        0
    };
    new_cursor
}
