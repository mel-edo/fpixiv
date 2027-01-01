use egui::{Color32, RichText, Rounding, Sense, Stroke, TextureId, Vec2};

use crate::controller::Controller;
use crate::state::{BookmarkRestrict, FeedMode, HistoryRange, RankingMode, UiState};
use crate::theme::{
    AMBER_500, BG_ELEVATED, BG_SURFACE, BORDER, BORDER_LIGHT, EMERALD_400, SKY_400, SKY_500,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::icons::{paint_keyboard, paint_reload, paint_user};

pub fn render_header(
    ui: &mut egui::Ui,
    state: &mut UiState,
    ctrl: &Controller,
    wordmark: Option<(TextureId, Vec2)>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);

        // Wordmark button -> Go Home (vertically aligned with 30px topbar buttons)
        let logo_clicked = if let Some((tex_id, size)) = wordmark {
            let scaled = size * (24.0 / size.y.max(1.0));
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(scaled.x + 4.0, 30.0), Sense::click());
            let draw_rect = egui::Rect::from_center_size(
                rect.center() + Vec2::new(0.0, 2.0),
                scaled,
            );
            let alpha = if resp.hovered() { 230 } else { 255 };
            ui.painter().image(
                tex_id,
                draw_rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
            );
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            resp.on_hover_text("Go to Home").clicked()
        } else {
            ui.button(RichText::new("fpixiv").strong().size(18.0).color(SKY_400))
                .clicked()
        };
        if logo_clicked {
            state.query_text.clear();
            state.query_error = None;
            ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
        }

        // Segmented Feed Tabs
        egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::symmetric(4.0, 3.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let tabs = [
                        (FeedMode::Recommended, "Home"),
                        (FeedMode::Ranking, "Ranking"),
                        (FeedMode::Bookmarks, "Bookmarks"),
                        (FeedMode::History, "History"),
                    ];
                    for (mode, label) in tabs {
                        let active = state.feed_mode == mode
                            || (mode == FeedMode::Recommended && state.feed_mode == FeedMode::Search);
                        let btn = egui::Button::new(
                            RichText::new(label)
                                .size(12.0)
                                .color(if active { Color32::WHITE } else { TEXT_SECONDARY }),
                        )
                        .fill(if active { SKY_500 } else { Color32::TRANSPARENT })
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(0.0, 24.0));
                        if ui.add(btn).clicked() {
                            state.query_text.clear();
                            state.query_error = None;
                            ctrl.load_feed(state, Some(mode), false, false);
                        }
                    }
                });
            });

        // Vector Reload Button (Home / Search)
        if matches!(state.feed_mode, FeedMode::Recommended | FeedMode::Search) {
            let has_pending = state.pending_home_feed.is_some();
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            let bg = if resp.hovered() && !state.feed_loading {
                BG_ELEVATED
            } else {
                BG_SURFACE
            };
            let border = if has_pending && !state.feed_loading {
                SKY_500
            } else {
                BORDER
            };
            ui.painter()
                .rect(rect, Rounding::same(8.0), bg, Stroke::new(1.0, border));
            let icon_col = if state.feed_loading || has_pending {
                SKY_400
            } else if resp.hovered() {
                Color32::WHITE
            } else {
                TEXT_SECONDARY
            };
            paint_reload(ui.painter(), rect.center(), 6.0, icon_col);
            if resp.hovered() && !state.feed_loading {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let tip = if has_pending {
                "New artworks available, click to refresh (Ctrl+R)"
            } else {
                "Reload Home feed (Ctrl+R)"
            };
            if resp.on_hover_text(tip).clicked() && !state.feed_loading {
                state.query_text.clear();
                state.query_error = None;
                ctrl.load_feed(state, Some(FeedMode::Recommended), true, false);
            }
        }

        // Mode-specific controls
        match state.feed_mode {
            FeedMode::Ranking => {
                let mut current = state.ranking_mode;
                egui::ComboBox::from_id_salt("ranking_mode_combo")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for m in [
                            RankingMode::Day,
                            RankingMode::Week,
                            RankingMode::Month,
                            RankingMode::DayR18,
                        ] {
                            ui.selectable_value(&mut current, m, m.label());
                        }
                    });
                if current != state.ranking_mode {
                    state.ranking_mode = current;
                    ctrl.load_feed(state, Some(FeedMode::Ranking), false, false);
                }
            }
            FeedMode::Bookmarks => {
                let mut current = state.bookmark_restrict;
                egui::ComboBox::from_id_salt("bookmark_restrict_combo")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for r in [BookmarkRestrict::Public, BookmarkRestrict::Private] {
                            ui.selectable_value(&mut current, r, r.label());
                        }
                    });
                if current != state.bookmark_restrict {
                    state.bookmark_restrict = current;
                    ctrl.load_feed(state, Some(FeedMode::Bookmarks), false, false);
                }
            }
            FeedMode::History if state.auth_status.has_refresh_token || state.auth_status.is_authenticated => {
                let mut current = state.history_range;
                egui::ComboBox::from_id_salt("history_range_combo")
                    .selected_text(current.label())
                    .show_ui(ui, |ui| {
                        for r in [
                            HistoryRange::All,
                            HistoryRange::Day,
                            HistoryRange::Week,
                            HistoryRange::Month,
                        ] {
                            ui.selectable_value(&mut current, r, r.label());
                        }
                    });
                if current != state.history_range {
                    state.history_range = current;
                    state.raw_artworks = state.filtered_history();
                    state.recompute_filtered();
                }
                if ui
                    .add(
                        egui::Button::new(RichText::new("Clear").size(12.0).color(TEXT_SECONDARY))
                            .fill(BG_SURFACE)
                            .stroke(Stroke::new(1.0, BORDER))
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(56.0, 28.0)),
                    )
                    .clicked()
                {
                    state.history_entries.clear();
                    state.raw_artworks.clear();
                    state.filtered_artworks.clear();
                    let _ = ctrl.core.presets.clear_view_history();
                }
            }
            _ => {}
        }

        // Right-side Auth & Settings buttons
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let auth_color = if state.auth_status.is_authenticated {
                EMERALD_400
            } else if state.auth_status.has_refresh_token {
                AMBER_500
            } else {
                TEXT_SECONDARY
            };
            let auth_tip = if state.auth_status.is_authenticated {
                format!(
                    "Connected: {}",
                    state.auth_status.user_name.as_deref().unwrap_or("Pixiv")
                )
            } else if state.auth_status.has_refresh_token {
                "Token saved (click to connect)".to_owned()
            } else {
                "Configure Pixiv Auth".to_owned()
            };

            let (auth_rect, auth_resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            ui.painter().rect(
                auth_rect,
                Rounding::same(8.0),
                if auth_resp.hovered() { BG_ELEVATED } else { BG_SURFACE },
                Stroke::new(1.0, BORDER),
            );
            paint_user(ui.painter(), auth_rect.center(), auth_color);
            if auth_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if auth_resp.on_hover_text(auth_tip).clicked() {
                state.auth_open = true;
            }

            let (kb_rect, kb_resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
            ui.painter().rect(
                kb_rect,
                Rounding::same(8.0),
                if kb_resp.hovered() { BG_ELEVATED } else { BG_SURFACE },
                Stroke::new(1.0, BORDER),
            );
            paint_keyboard(
                ui.painter(),
                kb_rect.center(),
                if kb_resp.hovered() { Color32::WHITE } else { TEXT_SECONDARY },
            );
            if kb_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if kb_resp.on_hover_text("Keyboard & Mouse Shortcuts").clicked() {
                state.shortcuts_open = true;
            }

            if ui
                .add(
                    egui::Button::new(RichText::new("Settings").size(12.0).color(TEXT_PRIMARY))
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER_LIGHT))
                        .rounding(Rounding::same(8.0))
                        .min_size(Vec2::new(72.0, 30.0)),
                )
                .clicked()
            {
                state.settings_status_msg = None;
                state.settings_open = true;
            }
        });
    });
}
