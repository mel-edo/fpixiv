use egui::{Color32, RichText, Rounding, Stroke, TextureId, Vec2};

use crate::controller::Controller;
use crate::state::{BookmarkRestrict, FeedMode, HistoryRange, RankingMode, UiState};
use crate::theme::{AMBER_500, BG_BASE, BG_ELEVATED, BG_SURFACE, BORDER, EMERALD_400, SKY_400, SKY_500, TEXT_PRIMARY, TEXT_SECONDARY};

pub fn render_header(
    ui: &mut egui::Ui,
    state: &mut UiState,
    ctrl: &Controller,
    wordmark: Option<(TextureId, Vec2)>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 6.0);

        // Wordmark button -> Go Home
        let logo_clicked = if let Some((tex_id, size)) = wordmark {
            let scaled = size * (26.0 / size.y.max(1.0));
            ui.add(egui::ImageButton::new((tex_id, scaled)).frame(false))
                .on_hover_text("Go to Home")
                .clicked()
        } else {
            ui.button(RichText::new("fpixiv").strong().size(18.0).color(SKY_400))
                .clicked()
        };
        if logo_clicked {
            state.query_text.clear();
            state.query_error = None;
            ctrl.load_feed(state, Some(FeedMode::Recommended), false, false);
        }

        // Feed Tabs
        egui::Frame::none()
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0, BORDER))
            .rounding(Rounding::same(8.0))
            .inner_margin(egui::Margin::symmetric(4.0, 3.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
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
                        .rounding(Rounding::same(6.0));
                        if ui.add(btn).clicked() {
                            state.query_text.clear();
                            state.query_error = None;
                            ctrl.load_feed(state, Some(mode), false, false);
                        }
                    }
                });
            });

        // Reload button (Home / Search)
        if matches!(state.feed_mode, FeedMode::Recommended | FeedMode::Search) {
            let has_pending = state.pending_home_feed.is_some();
            let reload_btn = egui::Button::new(
                RichText::new(if state.feed_loading { "⟳" } else { "↻" })
                    .size(14.0)
                    .color(if has_pending && !state.feed_loading {
                        SKY_400
                    } else {
                        TEXT_SECONDARY
                    }),
            )
            .fill(BG_SURFACE)
            .stroke(Stroke::new(
                1.0,
                if has_pending && !state.feed_loading { SKY_500 } else { BORDER },
            ))
            .rounding(Rounding::same(8.0));

            let tip = if has_pending {
                "New artworks available, click to refresh (Ctrl+R)"
            } else {
                "Reload Home feed (Ctrl+R)"
            };
            if ui.add_enabled(!state.feed_loading, reload_btn).on_hover_text(tip).clicked() {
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
            FeedMode::History => {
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
                            .rounding(Rounding::same(8.0)),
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

        // Right-side Settings & Auth buttons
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
            if ui
                .add(
                    egui::Button::new(RichText::new("👤").size(13.0).color(auth_color))
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .rounding(Rounding::same(8.0)),
                )
                .on_hover_text(auth_tip)
                .clicked()
            {
                state.auth_open = true;
            }

            if ui
                .add(
                    egui::Button::new(RichText::new("Settings").size(12.0).color(TEXT_PRIMARY))
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .rounding(Rounding::same(8.0)),
                )
                .clicked()
            {
                state.settings_status_msg = None;
                state.settings_open = true;
            }
        });
    });

    let _ = (BG_BASE, BG_ELEVATED);
}
