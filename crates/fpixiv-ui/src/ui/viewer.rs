use egui::{Align2, Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use fpixiv_core::models::{Artwork, SizeTier};

use crate::controller::{pick_next_related_seed, Controller};
use crate::state::{FeedMode, UiState, ViewMode};
use crate::textures::TextureManager;
use crate::theme::{
    AMBER_300, AMBER_500, BG_BASE, BG_ELEVATED, BG_SURFACE, BORDER, BORDER_LIGHT, EMERALD_400,
    ROSE_500, SKY_400, SKY_500, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::grid::{render_masonry_grid_inline, GridAction, GridRuntime};
use crate::ui::icons::{
    paint_chevron_left, paint_chevron_right, paint_close_x, paint_download, paint_download_all,
    paint_heart, paint_link,
};

pub fn render_viewer(
    ctx: &egui::Context,
    state: &mut UiState,
    ctrl: &Controller,
    textures: &mut TextureManager,
    related_grid: &mut GridRuntime,
) {
    let Some(art) = state.viewer.active_artwork.clone() else {
        return;
    };

    ctrl.sync_viewer_prefetch(state);

    // Handle closing fade-out
    let mut overlay_alpha = 1.0f32;
    if let Some(closing_at) = state.viewer.closing_start {
        let t = closing_at.elapsed().as_secs_f32() / 0.19;
        if t >= 1.0 {
            ctrl.finish_close_viewer(state);
            return;
        }
        overlay_alpha = 1.0 - t;
        ctx.request_repaint();
    }

    // Keyboard shortcuts inside viewer
    if !state.auth_open && !state.settings_open && !state.shortcuts_open && !state.query_focused {
        let mut go_prev = false;
        let mut go_next = false;
        let mut go_back = false;
        let mut toggle_zoom = false;
        let mut toggle_quality = false;
        let mut toggle_bm = false;
        let mut toggle_comments = false;
        let mut esc_pressed = false;

        ctx.input(|i| {
            if i.modifiers.alt && i.key_pressed(egui::Key::ArrowLeft) {
                go_back = true;
            } else if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A) {
                go_prev = true;
            } else if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D) {
                go_next = true;
            }
            if i.key_pressed(egui::Key::Space) {
                toggle_zoom = true;
            }
            if i.key_pressed(egui::Key::O) {
                toggle_quality = true;
            }
            if i.key_pressed(egui::Key::B) {
                toggle_bm = true;
            }
            if i.key_pressed(egui::Key::C) {
                toggle_comments = true;
            }
            if i.key_pressed(egui::Key::Escape) {
                esc_pressed = true;
            }
            if i.pointer.button_released(egui::PointerButton::Extra1) {
                go_back = true;
            }
        });

        if go_back {
            ctrl.go_back_artwork(state);
        }
        if esc_pressed {
            if state.viewer.scale > 1.0 || state.viewer.pan != Vec2::ZERO {
                state.viewer.scale = 1.0;
                state.viewer.pan = Vec2::ZERO;
            } else {
                ctrl.close_viewer(state);
            }
        }
        if toggle_zoom {
            if state.viewer.scale > 1.05 {
                state.viewer.scale = 1.0;
                state.viewer.pan = Vec2::ZERO;
            } else {
                state.viewer.scale = 2.0;
                state.viewer.pan = Vec2::ZERO;
                state.viewer.scroll_to_top = true;
            }
        }
        if toggle_quality {
            state.viewer.quality = match state.viewer.quality {
                SizeTier::Large => SizeTier::Original,
                _ => SizeTier::Large,
            };
            state.show_toast(if state.viewer.quality == SizeTier::Original {
                "Quality: Original"
            } else {
                "Quality: Large"
            });
        }
        if toggle_bm {
            let was_bm = art.is_bookmarked;
            ctrl.toggle_bookmark(state, &art);
            state.show_toast(if was_bm { "Removed bookmark" } else { "Bookmarked" });
        }
        if toggle_comments {
            state.viewer.show_comments = !state.viewer.show_comments;
            if state.viewer.show_comments {
                if let Some(ref c) = state.viewer.comments {
                    if c.items.is_empty() && !c.loading {
                        ctrl.load_comments(state, false);
                    }
                }
            }
        }
        if go_prev {
            viewer_prev(state, ctrl, &art);
        }
        if go_next {
            viewer_next(state, ctrl, &art);
        }
    }

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("fullscreen_viewer_overlay"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            ui.set_max_size(screen.size());
            ui.multiply_opacity(overlay_alpha);

            // Backdrop (rich dark scrim so background grid is heavily muted)
            ui.painter().rect_filled(
                screen,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 244),
            );

            // Top Toolbar (render right-side buttons first so long titles never clip them)
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(10, 10, 10, 240))
                .stroke(Stroke::new(1.0, BORDER))
                .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                .show(ui, |ui| {
                    ui.set_width(screen.width() - 28.0);
                    ui.horizontal(|ui| {
                        if ui.button("Esc").clicked() {
                            ctrl.close_viewer(state);
                        }
                        if !state.viewer.history_stack.is_empty()
                            && ui.button("← History").on_hover_text("Alt+Left").clicked()
                        {
                            ctrl.go_back_artwork(state);
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Info").size(12.0).color(if state.viewer.show_metadata {
                                            SKY_400
                                        } else {
                                            TEXT_PRIMARY
                                        }),
                                    )
                                    .fill(BG_SURFACE)
                                    .stroke(Stroke::new(
                                        1.0,
                                        if state.viewer.show_metadata { SKY_500 } else { BORDER_LIGHT },
                                    )),
                                )
                                .clicked()
                            {
                                state.viewer.show_metadata = !state.viewer.show_metadata;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Comments").size(12.0).color(if state.viewer.show_comments {
                                            SKY_400
                                        } else {
                                            TEXT_PRIMARY
                                        }),
                                    )
                                    .fill(BG_SURFACE)
                                    .stroke(Stroke::new(
                                        1.0,
                                        if state.viewer.show_comments { SKY_500 } else { BORDER_LIGHT },
                                    )),
                                )
                                .clicked()
                            {
                                state.viewer.show_comments = !state.viewer.show_comments;
                                if state.viewer.show_comments {
                                    if let Some(ref c) = state.viewer.comments {
                                        if c.items.is_empty() && !c.loading {
                                            ctrl.load_comments(state, false);
                                        }
                                    }
                                }
                            }

                            let is_orig = state.viewer.quality == SizeTier::Original;
                            let orig_ready = is_orig
                                && textures.is_cached_in_vram(
                                    art.id,
                                    state.viewer.current_page as u32,
                                    SizeTier::Original,
                                );
                            let orig_loading = is_orig && !orig_ready;
                            if orig_loading {
                                ctx.request_repaint();
                            }
                            let qual_label = if !is_orig {
                                "Large (O)"
                            } else if orig_loading {
                                "Original..."
                            } else {
                                "Original"
                            };
                            let qual_text_col = if !is_orig {
                                TEXT_PRIMARY
                            } else if orig_ready {
                                EMERALD_400
                            } else {
                                AMBER_300
                            };
                            let qual_fill = if !is_orig {
                                BG_SURFACE
                            } else if orig_ready {
                                Color32::from_rgba_unmultiplied(52, 211, 153, 35)
                            } else {
                                Color32::from_rgba_unmultiplied(245, 158, 11, 35)
                            };
                            let qual_stroke = if !is_orig {
                                BORDER_LIGHT
                            } else if orig_ready {
                                EMERALD_400
                            } else {
                                AMBER_500
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(qual_label).size(12.0).color(qual_text_col),
                                    )
                                    .fill(qual_fill)
                                    .stroke(Stroke::new(1.0, qual_stroke)),
                                )
                                .clicked()
                            {
                                state.viewer.quality = if is_orig {
                                    SizeTier::Large
                                } else {
                                    SizeTier::Original
                                };
                            }

                            if art.page_count > 1 {
                                if ui
                                    .button(if state.viewer.view_mode == ViewMode::Single {
                                        "Strip Mode"
                                    } else {
                                        "Single Page"
                                    })
                                    .clicked()
                                {
                                    state.viewer.view_mode = match state.viewer.view_mode {
                                        ViewMode::Single => ViewMode::Strip,
                                        ViewMode::Strip => ViewMode::Single,
                                    };
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} / {}",
                                        state.viewer.current_page + 1,
                                        art.page_count
                                    ))
                                    .monospace()
                                    .size(12.0)
                                    .color(TEXT_PRIMARY),
                                );
                            }

                            // Truncated Title & Artist in remaining left space
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("{}  by {}", art.title, art.user_name))
                                            .strong()
                                            .size(13.0)
                                            .color(Color32::WHITE),
                                    )
                                    .truncate(),
                                );
                            });
                        });
                    });
                });

            // Body: explicit non-overlapping rects so Related Artworks stays strictly below the stage
            // and Info / Comments sidebars are never pushed off-screen.
            let body_rect = ui.available_rect_before_wrap();
            let mut stage_w = body_rect.width();
            let meta_w = if state.viewer.show_metadata { 280.0 } else { 0.0 };
            let comm_anim = ctx.animate_bool_with_time(
                egui::Id::new("viewer_comments_anim"),
                state.viewer.show_comments,
                0.18,
            );
            let comm_ease = 1.0 - (1.0 - comm_anim).powi(3);
            let comments_w = 300.0 * comm_ease;
            stage_w = (stage_w - meta_w - comments_w).max(300.0);
            let body_h = body_rect.height().max(200.0);

            let stage_outer_rect = Rect::from_min_size(body_rect.min, Vec2::new(stage_w, body_h));
            ui.allocate_new_ui(
                egui::UiBuilder::new()
                    .max_rect(stage_outer_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
                |ui| {
                    ui.set_clip_rect(stage_outer_rect);
                    egui::ScrollArea::vertical()
                        .id_salt(("viewer_scroll", art.id, state.viewer.open_seq))
                        .max_height(body_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(stage_w);
                            if state.viewer.scroll_to_top {
                                state.viewer.scroll_to_top = false;
                                let top_rect = Rect::from_min_size(
                                    ui.min_rect().min,
                                    Vec2::new(1.0, 1.0),
                                );
                                ui.scroll_to_rect(top_rect, Some(egui::Align::TOP));
                            }
                            let stage_h = if state.viewer.scale > 1.0 {
                                (body_h - 12.0).max(320.0)
                            } else {
                                (body_h - 135.0).max(300.0)
                            };
                            let stage_rect = ui.allocate_exact_size(
                                Vec2::new(stage_w, stage_h),
                                Sense::click_and_drag(),
                            );

                            if state.viewer.view_mode == ViewMode::Single {
                                render_single_or_hstrip_stage(
                                    ui,
                                    ctx,
                                    stage_rect.0,
                                    stage_rect.1,
                                    state,
                                    ctrl,
                                    textures,
                                    &art,
                                );
                            } else {
                                // Vertical Strip Mode
                                for (idx, page_urls) in art.pages.iter().enumerate() {
                                    let ratio = art.width.max(1) as f32 / art.height.max(1) as f32;
                                    let max_w = (stage_w - 48.0).min(880.0);
                                    let h = (max_w / ratio).min(body_h * 1.4);
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::new(stage_w, h), Sense::hover());
                                    let box_rect =
                                        Rect::from_center_size(r.center(), Vec2::new(max_w, h));
                                    if ui.is_rect_visible(box_rect.expand(body_h * 1.5)) {
                                        draw_progressive_image(
                                            ui.painter(),
                                            ctx,
                                            textures,
                                            &art,
                                            idx,
                                            page_urls,
                                            state.viewer.quality,
                                            box_rect,
                                            1.0,
                                        );
                                    }
                                    ui.add_space(12.0);
                                }
                            }

                            // Pre-decode upcoming pages into VRAM in the background
                            if art.page_count > 1 {
                                let start = (state.viewer.current_page + 1).min(art.pages.len());
                                let end = (state.viewer.current_page + 5).min(art.pages.len());
                                for p in start..end {
                                    let urls = &art.pages[p];
                                    let url = match state.viewer.quality {
                                        SizeTier::Original if !urls.original.is_empty() => {
                                            &urls.original
                                        }
                                        _ if !urls.large.is_empty() => &urls.large,
                                        _ => &urls.medium,
                                    };
                                    textures.predecode_page(
                                        ctx,
                                        art.id,
                                        p as u32,
                                        state.viewer.quality,
                                        url,
                                    );
                                }
                            }

                            // Inline Related Artworks below stage with generous clickable gutters to exit viewer
                            ui.add_space(16.0);
                            ui.separator();
                            ui.add_space(10.0);
                            let rel_pad = (stage_w * 0.11).clamp(56.0, 160.0);
                            let rel_w = (stage_w - rel_pad * 2.0).max(260.0);
                            ui.horizontal(|ui| {
                                ui.add_space(rel_pad + 16.0);
                                ui.label(
                                    RichText::new("Related Artworks")
                                        .strong()
                                        .size(14.0)
                                        .color(TEXT_PRIMARY),
                                );
                            });

                            let rel_items: Vec<Artwork> = state
                                .viewer
                                .related
                                .as_ref()
                                .map(|r| {
                                    r.items
                                        .iter()
                                        .filter(|a| {
                                            !state.is_blacklisted(a)
                                                && fpixiv_core::query::evaluate_artwork(
                                                    &fpixiv_core::query::QueryNode::MatchAll,
                                                    a,
                                                    &state.local_filters,
                                                )
                                        })
                                        .cloned()
                                        .collect()
                                })
                                .unwrap_or_default();
                            let rel_loading =
                                state.viewer.related.as_ref().is_some_and(|r| r.loading);
                            let rel_exhausted =
                                state.viewer.related.as_ref().is_some_and(|r| r.exhausted);
                            let rel_error =
                                state.viewer.related.as_ref().and_then(|r| r.error.clone());

                            let mut close_from_gutter = false;
                            let mut rel_grid_rect = Rect::NOTHING;
                            if !rel_items.is_empty() {
                                ui.horizontal_top(|ui| {
                                    ui.add_space(rel_pad);
                                    let grid_resp = ui.allocate_ui(Vec2::new(rel_w, 0.0), |ui| {
                                        ui.set_width(rel_w);
                                        if let Some(act) = render_masonry_grid_inline(
                                            ui,
                                            ctx,
                                            &rel_items,
                                            state.ui_zoom,
                                            210.0,
                                            rel_loading,
                                            1.0,
                                            textures,
                                            ctrl,
                                            related_grid,
                                        ) {
                                            match act {
                                                GridAction::Select(rel_art, r) => {
                                                    ctrl.open_artwork(state, rel_art, 0, true, Some(r));
                                                }
                                                GridAction::Enqueue(rel_art) => {
                                                    ctrl.enqueue_artwork(state, rel_art);
                                                    state.show_toast("Added to Up Next");
                                                }
                                                GridAction::ToggleBookmark(rel_art) => {
                                                    let was_bm = rel_art.is_bookmarked;
                                                    ctrl.toggle_bookmark(state, &rel_art);
                                                    state.show_toast(if was_bm { "Removed bookmark" } else { "Bookmarked" });
                                                }
                                                GridAction::CopyLink(rel_art) => {
                                                    ctx.copy_text(format!("https://www.pixiv.net/artworks/{}", rel_art.id));
                                                    state.show_toast("Copied artwork link");
                                                }
                                                GridAction::DownloadOriginal(rel_art) => {
                                                    ctrl.download_artwork_original(&rel_art);
                                                    state.show_toast("Downloading original...");
                                                }
                                                GridAction::RemoveFromHistory(_) => {}
                                                GridAction::LoadMore => {
                                                    load_more_related(state, ctrl);
                                                }
                                            }
                                        }
                                    });
                                    rel_grid_rect = grid_resp.response.rect;
                                });
                            } else if rel_loading {
                                // Static skeleton placeholders while related artworks load
                                ui.add_space(8.0);
                                ui.horizontal_top(|ui| {
                                    ui.add_space(rel_pad);
                                    let cols = ((rel_w / 220.0).floor() as usize).clamp(2, 5);
                                    let gap = 12.0;
                                    let card_w = (rel_w - gap * (cols as f32 - 1.0)) / cols as f32;
                                    let (skel_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(rel_w, (card_w * 1.25).round() + 16.0),
                                        Sense::hover(),
                                    );
                                    rel_grid_rect = skel_rect;
                                    for c in 0..cols {
                                        let r = Rect::from_min_size(
                                            Pos2::new(
                                                skel_rect.min.x + c as f32 * (card_w + gap),
                                                skel_rect.min.y + 8.0,
                                            ),
                                            Vec2::new(card_w, (card_w * 1.25).round()),
                                        );
                                        ui.painter().rect(
                                            r,
                                            Rounding::same(8.0),
                                            BG_SURFACE,
                                            Stroke::new(1.0, BORDER),
                                        );
                                    }
                                });
                            }
                            if state.viewer.scale <= 1.0
                                && rel_grid_rect != Rect::NOTHING
                                && ctx.input(|i| i.pointer.primary_clicked())
                            {
                                if let Some(pos) = ctx.pointer_interact_pos() {
                                    if stage_outer_rect.contains(pos)
                                        && pos.y >= rel_grid_rect.min.y
                                        && !rel_grid_rect.contains(pos)
                                    {
                                        close_from_gutter = true;
                                    }
                                }
                            }
                            if close_from_gutter {
                                ctrl.close_viewer(state);
                            }
                            if let Some(err) = rel_error {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.add_space(rel_pad);
                                    ui.label(RichText::new(err).size(11.5).color(ROSE_500));
                                    if ui.button("Retry").clicked() {
                                        load_more_related(state, ctrl);
                                    }
                                });
                            } else if rel_exhausted {
                                ui.centered_and_justified(|ui| {
                                    ui.label(
                                        RichText::new("End of related artworks")
                                            .size(12.0)
                                            .color(TEXT_MUTED),
                                    );
                                });
                            } else if !rel_loading && !rel_items.is_empty() {
                                ui.add_space(6.0);
                                ui.vertical_centered(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Load More Related")
                                                    .size(12.0)
                                                    .color(TEXT_PRIMARY),
                                            )
                                            .fill(BG_SURFACE)
                                            .stroke(Stroke::new(1.0, BORDER_LIGHT))
                                            .rounding(Rounding::same(8.0))
                                            .min_size(Vec2::new(140.0, 28.0)),
                                        )
                                        .clicked()
                                    {
                                        load_more_related(state, ctrl);
                                    }
                                });
                            }
                        });
                },
            );

            let mut side_x = body_rect.min.x + stage_w;
            if state.viewer.show_metadata {
                let meta_rect = Rect::from_min_size(
                    Pos2::new(side_x, body_rect.min.y),
                    Vec2::new(meta_w, body_h),
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(meta_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_clip_rect(meta_rect);
                        render_metadata_sidebar(ui, state, ctrl, &art, body_h);
                    },
                );
                side_x += meta_w;
            }

            if comm_ease > 0.01 {
                let comm_rect = Rect::from_min_size(
                    Pos2::new(side_x, body_rect.min.y),
                    Vec2::new(comments_w, body_h),
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(comm_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_clip_rect(comm_rect);
                        ui.multiply_opacity(comm_ease);
                        render_comments_drawer(ui, state, ctrl, body_h);
                    },
                );
            }

            // Save Toast with smooth fade-in and fade-out
            if let Some((ref title, ref folder, is_err, started)) = state.viewer.toast.clone() {
                let elapsed = started.elapsed().as_secs_f32();
                let duration = 4.0f32;
                if elapsed < duration {
                    let fade_in = (elapsed / 0.18).clamp(0.0, 1.0);
                    let fade_out = ((duration - elapsed) / 0.25).clamp(0.0, 1.0);
                    let t_alpha = fade_in.min(fade_out);
                    if t_alpha < 1.0 {
                        ctx.request_repaint();
                    }
                    egui::Area::new(egui::Id::new("viewer_save_toast"))
                        .order(egui::Order::Foreground)
                        .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -20.0))
                        .show(ctx, |ui| {
                            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                            ui.multiply_opacity(t_alpha);
                            egui::Frame::none()
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0, if is_err { ROSE_500 } else { EMERALD_400 }))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(title)
                                                .strong()
                                                .size(12.0)
                                                .color(if is_err { ROSE_500 } else { EMERALD_400 }),
                                        );
                                        if let Some(f) = folder {
                                            ui.label(RichText::new(f).monospace().size(11.0).color(TEXT_PRIMARY));
                                        }
                                        let (x_rect, x_resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                        ui.painter().circle_filled(
                                            x_rect.center(),
                                            10.0,
                                            if x_resp.hovered() {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 35)
                                            } else {
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 16)
                                            },
                                        );
                                        paint_close_x(
                                            ui.painter(),
                                            x_rect.center(),
                                            3.5,
                                            if x_resp.hovered() { Color32::WHITE } else { TEXT_SECONDARY },
                                        );
                                        if x_resp.hovered() {
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if x_resp.clicked() {
                                            state.viewer.toast = None;
                                        }
                                    });
                                });
                        });
                } else {
                    state.viewer.toast = None;
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn render_single_or_hstrip_stage(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    stage_rect: Rect,
    stage_resp: egui::Response,
    state: &mut UiState,
    ctrl: &Controller,
    textures: &mut TextureManager,
    art: &Artwork,
) {
    // Cursor-anchored Ctrl+Scroll zoom (or normal wheel when zoomed > 1x), isolated from outer ScrollArea
    let scroll_delta = state.viewer.zoom_scroll_delta_y;
    if stage_resp.hovered() && scroll_delta.abs() > 0.1 {
        let prev_scale = state.viewer.scale;
        let factor = (1.0 + scroll_delta * 0.004).clamp(0.75, 1.35);
        let next_scale = (prev_scale * factor).clamp(1.0, 8.0);
        if (next_scale - 1.0).abs() < 0.01 {
            state.viewer.scale = 1.0;
            state.viewer.pan = Vec2::ZERO;
        } else if let Some(pointer) = ctx.pointer_hover_pos() {
            let c = pointer - stage_rect.center();
            let ratio = next_scale / prev_scale;
            state.viewer.pan = c - (c - state.viewer.pan) * ratio;
            state.viewer.scale = next_scale;
        }
    }

    let was_zoomed = state.viewer.scale > 1.0;
    let mut just_toggled_zoom = false;
    if stage_resp.double_clicked() {
        just_toggled_zoom = true;
        if state.viewer.scale > 1.05 {
            state.viewer.scale = 1.0;
            state.viewer.pan = Vec2::ZERO;
        } else {
            state.viewer.scale = 2.0;
            state.viewer.pan = Vec2::ZERO;
            state.viewer.scroll_to_top = true;
        }
    }
    if state.viewer.scale > 1.0 && stage_resp.dragged() {
        state.viewer.pan += stage_resp.drag_delta();
    }

    // Fit image rect with FLIP open animation
    let ratio = art.width.max(1) as f32 / art.height.max(1) as f32;
    let max_w = stage_rect.width() - 32.0;
    let max_h = stage_rect.height() - 16.0;

    if art.page_count > 1 && state.viewer.scale <= 1.0 {
        // Horizontal side-by-side multi-page strip (centered on active page, peeking neighbors)
        let slide_w = (stage_rect.width() * 0.78).min(max_h * ratio);
        let slide_h = max_h.min((stage_rect.width() * 0.78) / ratio);
        let gap = 16.0f32;
        let stride = slide_w + gap;
        let target_offset = state.viewer.current_page as f32 * stride;

        if state.viewer.last_hscroll_page.map(|(id, _)| id) != Some(art.id) {
            state.viewer.hscroll_offset = target_offset;
        } else if (state.viewer.hscroll_offset - target_offset).abs() > 0.5 {
            state.viewer.hscroll_offset += (target_offset - state.viewer.hscroll_offset) * 0.22;
            ctx.request_repaint();
        } else {
            state.viewer.hscroll_offset = target_offset;
        }
        state.viewer.last_hscroll_page = Some((art.id, state.viewer.current_page));

        let mut clicked_slide: Option<usize> = None;
        let mut clicked_on_any_slide = false;

        for (idx, page_urls) in art.pages.iter().enumerate() {
            let offset_x = idx as f32 * stride - state.viewer.hscroll_offset;
            let slide_center = Pos2::new(stage_rect.center().x + offset_x, stage_rect.center().y);
            let mut slide_rect = Rect::from_center_size(slide_center, Vec2::new(slide_w, slide_h));

            if slide_rect.max.x < stage_rect.min.x - 40.0
                || slide_rect.min.x > stage_rect.max.x + 40.0
            {
                continue;
            }

            if idx == state.viewer.current_page {
                if let (Some(src), Some(started)) =
                    (state.viewer.open_source_rect, state.viewer.open_anim_start)
                {
                    let t = (started.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                    if t < 1.0 {
                        let ease = 1.0 - (1.0 - t).powi(3);
                        slide_rect = Rect::from_min_max(
                            src.min.lerp(slide_rect.min, ease),
                            src.max.lerp(slide_rect.max, ease),
                        );
                        ctx.request_repaint();
                    } else {
                        state.viewer.open_anim_start = None;
                    }
                }
            }

            if idx.abs_diff(state.viewer.current_page) <= 3 {
                draw_progressive_image(
                    ui.painter(),
                    ctx,
                    textures,
                    art,
                    idx,
                    page_urls,
                    state.viewer.quality,
                    slide_rect,
                    1.0,
                );
            } else {
                ui.painter().rect(
                    slide_rect,
                    Rounding::same(6.0),
                    BG_SURFACE,
                    Stroke::new(1.0, BORDER),
                );
            }

            let slide_resp =
                ui.interact(slide_rect, ui.id().with(("hslide", art.id, idx)), Sense::click());
            if slide_resp.hovered() && idx != state.viewer.current_page {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if slide_resp.double_clicked() && idx == state.viewer.current_page {
                just_toggled_zoom = true;
                state.viewer.scale = 2.0;
                state.viewer.pan = Vec2::ZERO;
                state.viewer.scroll_to_top = true;
            } else if slide_resp.clicked() {
                clicked_on_any_slide = true;
                if idx != state.viewer.current_page {
                    clicked_slide = Some(idx);
                }
            }
        }

        if let Some(idx) = clicked_slide {
            state.viewer.current_page = idx;
        } else if !was_zoomed && !just_toggled_zoom && !clicked_on_any_slide && stage_resp.clicked() {
            ctrl.close_viewer(state);
        }
    } else {
        let fit_w = max_w.min(max_h * ratio);
        let fit_h = max_h.min(max_w / ratio);

        let page_idx = state.viewer.current_page.min(art.pages.len().saturating_sub(1));
        if let Some(page_urls) = art.pages.get(page_idx) {
            let mut target_rect = Rect::from_center_size(
                stage_rect.center() + state.viewer.pan,
                Vec2::new(fit_w * state.viewer.scale, fit_h * state.viewer.scale),
            );

            if let (Some(src), Some(started)) =
                (state.viewer.open_source_rect, state.viewer.open_anim_start)
            {
                let t = (started.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                if t < 1.0 {
                    let ease = 1.0 - (1.0 - t).powi(3);
                    target_rect = Rect::from_min_max(
                        src.min.lerp(target_rect.min, ease),
                        src.max.lerp(target_rect.max, ease),
                    );
                    ctx.request_repaint();
                } else {
                    state.viewer.open_anim_start = None;
                }
            }

            let stage_painter = ui.painter().with_clip_rect(stage_rect);
            let mut drew_ugoira = false;
            if art.is_ugoira {
                if let Some(ref mut ugoira) = state.viewer.ugoira {
                    if ugoira.illust_id == art.id && !ugoira.frames.is_empty() {
                        if ugoira.playing {
                            let delay = ugoira.frames[ugoira.current_frame].1.max(16);
                            let elapsed = ugoira.last_advance.elapsed().as_millis() as u64;
                            if elapsed >= delay {
                                ugoira.current_frame =
                                    (ugoira.current_frame + 1) % ugoira.frames.len();
                                ugoira.last_advance = std::time::Instant::now();
                                let next_delay = ugoira.frames[ugoira.current_frame].1.max(16);
                                ctx.request_repaint_after(std::time::Duration::from_millis(
                                    next_delay,
                                ));
                            } else {
                                ctx.request_repaint_after(std::time::Duration::from_millis(
                                    delay - elapsed,
                                ));
                            }
                        }
                        let tex_id = ugoira.frames[ugoira.current_frame].0.id();
                        stage_painter.image(
                            tex_id,
                            target_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        drew_ugoira = true;
                    }
                }
            }
            if !drew_ugoira {
                draw_progressive_image(
                    &stage_painter,
                    ctx,
                    textures,
                    art,
                    page_idx,
                    page_urls,
                    state.viewer.quality,
                    target_rect,
                    1.0,
                );
            }

            if art.is_ugoira {
                let pill_pos = Pos2::new(stage_rect.min.x + 16.0, stage_rect.max.y - 36.0);
                let pill_rect = Rect::from_min_size(pill_pos, Vec2::new(96.0, 24.0));
                let pill_resp =
                    ui.interact(pill_rect, ui.id().with("ugoira_toggle"), Sense::click());
                let label = if state.viewer.ugoira_loading {
                    "Loading GIF..."
                } else if state.viewer.ugoira.as_ref().is_some_and(|u| u.playing) {
                    "GIF · Playing"
                } else {
                    "GIF · Paused"
                };
                ui.painter().rect(
                    pill_rect,
                    Rounding::same(12.0),
                    if pill_resp.hovered() {
                        BG_ELEVATED
                    } else {
                        Color32::from_rgba_unmultiplied(12, 12, 12, 195)
                    },
                    Stroke::new(1.0, BORDER),
                );
                ui.painter().text(
                    pill_rect.center(),
                    Align2::CENTER_CENTER,
                    label,
                    egui::FontId::proportional(11.0),
                    Color32::WHITE,
                );
                if pill_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if pill_resp.clicked() {
                    if let Some(ref mut ugoira) = state.viewer.ugoira {
                        ugoira.playing = !ugoira.playing;
                        ugoira.last_advance = std::time::Instant::now();
                    }
                }
            }

            if !was_zoomed
                && !just_toggled_zoom
                && state.viewer.scale <= 1.0
                && stage_resp.clicked()
                && ctx
                    .pointer_interact_pos()
                    .is_some_and(|p| !target_rect.contains(p))
            {
                ctrl.close_viewer(state);
            }
        }
    }

    // Left / Right vector nav buttons
    let prev_center = Pos2::new(stage_rect.min.x + 28.0, stage_rect.center().y);
    let prev_rect = Rect::from_center_size(prev_center, Vec2::splat(38.0));
    let prev_resp = ui.interact(prev_rect, ui.id().with("viewer_prev_btn"), Sense::click());
    ui.painter().circle(
        prev_center,
        19.0,
        Color32::from_rgba_unmultiplied(12, 12, 12, if prev_resp.hovered() { 230 } else { 185 }),
        Stroke::new(1.0, BORDER),
    );
    paint_chevron_left(ui.painter(), prev_center, 6.0, Color32::WHITE);
    if prev_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if prev_resp.on_hover_text("Previous (Left / A)").clicked() {
        viewer_prev(state, ctrl, art);
    }

    let next_center = Pos2::new(stage_rect.max.x - 28.0, stage_rect.center().y);
    let next_rect = Rect::from_center_size(next_center, Vec2::splat(38.0));
    let next_resp = ui.interact(next_rect, ui.id().with("viewer_next_btn"), Sense::click());
    ui.painter().circle(
        next_center,
        19.0,
        Color32::from_rgba_unmultiplied(12, 12, 12, if next_resp.hovered() { 230 } else { 185 }),
        Stroke::new(1.0, BORDER),
    );
    paint_chevron_right(ui.painter(), next_center, 6.0, Color32::WHITE);
    if next_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if next_resp.on_hover_text("Next (Right / D)").clicked() {
        viewer_next(state, ctrl, art);
    }

    // Bottom-right floating action buttons: Save All, Download, Bookmark
    // Shift above Up Next queue when it's visible in the bottom-right corner
    let queue_visible =
        !state.viewer.queue.is_empty() && !state.viewer.show_metadata && !state.viewer.show_comments;
    let bottom_y = if queue_visible {
        stage_rect.max.y - 96.0
    } else {
        stage_rect.max.y - 28.0
    };
    let mut rx = stage_rect.max.x - 28.0;

    let heart_center = Pos2::new(rx, bottom_y);
    let heart_rect = Rect::from_center_size(heart_center, Vec2::splat(38.0));
    let heart_resp = ui.interact(heart_rect, ui.id().with("viewer_heart_btn"), Sense::click());
    let heart_bg = if art.is_bookmarked {
        ROSE_500
    } else if heart_resp.hovered() {
        Color32::from_rgba_unmultiplied(244, 63, 94, 210)
    } else {
        Color32::from_rgba_unmultiplied(12, 12, 12, 185)
    };
    ui.painter().circle(
        heart_center,
        19.0,
        heart_bg,
        Stroke::new(1.0, BORDER),
    );
    paint_heart(ui.painter(), heart_center, 7.2, art.is_bookmarked, Color32::WHITE);
    if heart_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if heart_resp
        .on_hover_text(format!("Bookmark (B) · {}", art.total_bookmarks))
        .clicked()
    {
        let was_bm = art.is_bookmarked;
        ctrl.toggle_bookmark(state, art);
        state.show_toast(if was_bm { "Removed bookmark" } else { "Bookmarked" });
    }
    rx -= 46.0;

    let link_center = Pos2::new(rx, bottom_y);
    let link_rect = Rect::from_center_size(link_center, Vec2::splat(38.0));
    let link_resp = ui.interact(link_rect, ui.id().with("viewer_copy_link_btn"), Sense::click());
    ui.painter().circle(
        link_center,
        19.0,
        if link_resp.hovered() {
            SKY_500
        } else {
            Color32::from_rgba_unmultiplied(12, 12, 12, 185)
        },
        Stroke::new(1.0, BORDER),
    );
    paint_link(ui.painter(), link_center, Color32::WHITE);
    if link_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if link_resp.on_hover_text("Copy artwork link").clicked() {
        ctx.copy_text(format!("https://www.pixiv.net/artworks/{}", art.id));
        state.show_toast("Copied artwork link");
    }
    rx -= 46.0;

    let dl_center = Pos2::new(rx, bottom_y);
    let dl_rect = Rect::from_center_size(dl_center, Vec2::splat(38.0));
    let dl_resp = ui.interact(dl_rect, ui.id().with("viewer_dl_btn"), Sense::click());
    ui.painter().circle(
        dl_center,
        19.0,
        if dl_resp.hovered() {
            SKY_500
        } else {
            Color32::from_rgba_unmultiplied(12, 12, 12, 185)
        },
        Stroke::new(1.0, BORDER),
    );
    paint_download(ui.painter(), dl_center, Color32::WHITE);
    if dl_resp.hovered() {
        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if dl_resp.on_hover_text("Download original (current page)").clicked() {
        ctrl.download_pages(state, false);
    }
    rx -= 46.0;

    if art.page_count > 1 {
        let dl_all_center = Pos2::new(rx, bottom_y);
        let dl_all_rect = Rect::from_center_size(dl_all_center, Vec2::splat(38.0));
        let dl_all_resp = ui.interact(dl_all_rect, ui.id().with("viewer_dl_all_btn"), Sense::click());
        ui.painter().circle(
            dl_all_center,
            19.0,
            if dl_all_resp.hovered() {
                SKY_500
            } else {
                Color32::from_rgba_unmultiplied(12, 12, 12, 185)
            },
            Stroke::new(1.0, BORDER),
        );
        paint_download_all(ui.painter(), dl_all_center, Color32::WHITE);
        if dl_all_resp.hovered() {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if dl_all_resp
            .on_hover_text(format!("Save all {} pages (original)", art.page_count))
            .clicked()
        {
            ctrl.download_pages(state, true);
        }
    }

    // PrefetchBar for multi-page artworks: small & semi-transparent by default,
    // smoothly expands and becomes opaque on hover with `current/total` counter.
    if art.page_count > 1 {
        let seg_count = art.page_count as usize;
        let pbar_id = ui.id().with(("pbar_pill", art.id));
        let prev_hover = ctx.data_mut(|d| d.get_temp::<bool>(pbar_id).unwrap_or(false));
        let ease = ctx.animate_bool_with_time(pbar_id.with("anim"), prev_hover, 0.16);

        let counter_str = format!("{}/{}", state.viewer.current_page + 1, seg_count);
        let font_size = 10.0 + 2.0 * ease;
        let counter_w = counter_str.len() as f32 * (6.2 + 1.0 * ease) + 6.0;

        let base_seg_w = ((260.0 / seg_count as f32).clamp(5.0, 18.0)).floor();
        let seg_w = base_seg_w * (1.0 + 0.25 * ease);
        let gap = 2.0 + 1.0 * ease;
        let segs_w = seg_count as f32 * seg_w + (seg_count.saturating_sub(1)) as f32 * gap;

        let pad_x = 8.0 + 4.0 * ease;
        let pill_w = pad_x * 2.0 + counter_w + 6.0 + segs_w;
        let pill_h = 18.0 + 8.0 * ease;
        let pill_rect = Rect::from_center_size(
            Pos2::new(stage_rect.center().x, stage_rect.max.y - 20.0 - 2.0 * ease),
            Vec2::new(pill_w, pill_h),
        );

        let now_hover = ui.rect_contains_pointer(pill_rect.expand(4.0));
        if now_hover != prev_hover {
            ctx.data_mut(|d| d.insert_temp(pbar_id, now_hover));
            ctx.request_repaint();
        }

        let alpha = 0.48 + 0.52 * ease;
        let a_u8 = (alpha * 255.0).round() as u8;
        ui.painter().rect(
            pill_rect,
            Rounding::same(pill_h * 0.5),
            Color32::from_rgba_unmultiplied(12, 12, 12, (235.0 * alpha).round() as u8),
            Stroke::new(
                1.0,
                Color32::from_rgba_unmultiplied(BORDER_LIGHT.r(), BORDER_LIGHT.g(), BORDER_LIGHT.b(), a_u8),
            ),
        );

        ui.painter().text(
            Pos2::new(pill_rect.min.x + pad_x, pill_rect.center().y),
            Align2::LEFT_CENTER,
            &counter_str,
            egui::FontId::monospace(font_size),
            Color32::from_rgba_unmultiplied(245, 245, 245, a_u8),
        );

        let seg_h = 4.0 + 4.0 * ease;
        let start_x = pill_rect.min.x + pad_x + counter_w + 6.0;
        let seg_y = pill_rect.center().y - seg_h * 0.5;
        for p in 0..seg_count {
            let seg = Rect::from_min_size(
                Pos2::new(start_x + p as f32 * (seg_w + gap), seg_y),
                Vec2::new(seg_w, seg_h),
            );
            let cached = textures.is_cached_in_vram(art.id, p as u32, state.viewer.quality);
            let base_col = if p == state.viewer.current_page {
                SKY_400
            } else if cached {
                EMERALD_400
            } else {
                BORDER_LIGHT
            };
            let color = Color32::from_rgba_unmultiplied(
                base_col.r(),
                base_col.g(),
                base_col.b(),
                a_u8,
            );
            ui.painter().rect_filled(seg, Rounding::same(seg_h * 0.45), color);
            let seg_resp = ui.interact(seg.expand2(Vec2::new(0.0, 4.0)), ui.id().with(("pbar", p)), Sense::click());
            if seg_resp.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if seg_resp
                .on_hover_text(format!(
                    "Page {}/{} ({})",
                    p + 1,
                    seg_count,
                    if cached { "ready" } else { "loading" }
                ))
                .clicked()
            {
                state.viewer.current_page = p;
                state.viewer.scale = 1.0;
                state.viewer.pan = Vec2::ZERO;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_progressive_image(
    painter: &egui::Painter,
    ctx: &egui::Context,
    textures: &mut TextureManager,
    art: &Artwork,
    page: usize,
    urls: &fpixiv_core::models::PageUrls,
    tier: SizeTier,
    rect: Rect,
    alpha: f32,
) {
    let target_url = match tier {
        SizeTier::Original if !urls.original.is_empty() => &urls.original,
        _ if !urls.large.is_empty() => &urls.large,
        _ => &urls.medium,
    };

    if let Some((tex_id, tex_size, fade)) = textures.get_or_request(ctx, art.id, page as u32, tier, target_url) {
        let a = ((fade * alpha) * 255.0).round() as u8;
        let contained = contain_rect(rect, tex_size);
        painter.image(
            tex_id,
            contained,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, a),
        );
    } else {
        // Never dim the current image while upgrading to Original; keep Large (or Medium) at full opacity.
        let fallback = if tier == SizeTier::Original && !urls.large.is_empty() {
            textures.get_or_request(ctx, art.id, page as u32, SizeTier::Large, &urls.large)
        } else {
            None
        };
        let fallback = fallback.or_else(|| {
            let med_url = if !urls.medium.is_empty() {
                &urls.medium
            } else {
                &urls.square_medium
            };
            textures.get_or_request(ctx, art.id, page as u32, SizeTier::Medium, med_url)
        });

        if let Some((tex_id, tex_size, _)) = fallback {
            let contained = contain_rect(rect, tex_size);
            painter.image(
                tex_id,
                contained,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::from_rgba_unmultiplied(255, 255, 255, (255.0 * alpha) as u8),
            );
        } else {
            painter.rect(rect, Rounding::same(6.0), BG_SURFACE, Stroke::new(1.0, BORDER));
        }
    }
}

/// Computes an `object-fit: contain` rect inside `bounds` using the actual texture dimensions,
/// preventing squishing or stretching when multi-page artworks have mixed aspect ratios.
fn contain_rect(bounds: Rect, tex_size: [usize; 2]) -> Rect {
    let tw = tex_size[0].max(1) as f32;
    let th = tex_size[1].max(1) as f32;
    let tex_aspect = tw / th;
    let bw = bounds.width().max(1.0);
    let bh = bounds.height().max(1.0);
    let box_aspect = bw / bh;
    if (tex_aspect - box_aspect).abs() < 0.005 {
        return bounds;
    }
    let (w, h) = if tex_aspect > box_aspect {
        (bw, bw / tex_aspect)
    } else {
        (bh * tex_aspect, bh)
    };
    Rect::from_center_size(bounds.center(), Vec2::new(w, h))
}

fn render_metadata_sidebar(
    ui: &mut egui::Ui,
    state: &mut UiState,
    ctrl: &Controller,
    art: &Artwork,
    height: f32,
) {
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(256.0);
            ui.set_height(height - 24.0);
            egui::ScrollArea::vertical().id_salt("meta_sidebar").show(ui, |ui| {
                ui.label(RichText::new(&art.title).strong().size(14.0).color(Color32::WHITE));
                if ui
                    .link(RichText::new(format!("{} (ID {})", art.user_name, art.user_id)).size(12.0).color(SKY_400))
                    .clicked()
                {
                    state.query_text = art.user_name.clone();
                    ctrl.close_viewer(state);
                    ctrl.load_feed(state, Some(FeedMode::Search), false, true);
                }

                ui.add_space(10.0);
                egui::Frame::none()
                    .fill(BG_BASE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(8.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Resolution").size(10.0).color(TEXT_MUTED));
                                ui.label(RichText::new(format!("{}×{}", art.width, art.height)).monospace().size(12.0));
                            });
                            ui.add_space(16.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new("Views / Likes").size(10.0).color(TEXT_MUTED));
                                ui.label(RichText::new(format!("{} / {}", art.total_view, art.total_bookmarks)).monospace().size(12.0));
                            });
                        });
                    });

                ui.add_space(12.0);
                ui.label(RichText::new("Tags (Click: AND · Shift: NOT · Alt: OR)").size(11.0).color(TEXT_SECONDARY));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for tag in &art.tags {
                        let tr_opt = tag
                            .translated_name
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case(&tag.name))
                            .map(str::to_owned)
                            .or_else(|| {
                                if !tag.name.is_ascii() {
                                    ctrl.core.presets.lookup_alias(&tag.name).ok().flatten()
                                } else {
                                    None
                                }
                            });

                        let mut job = egui::text::LayoutJob::default();
                        job.append(
                            &format!("#{}", tag.name),
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::proportional(11.0),
                                color: TEXT_PRIMARY,
                                ..Default::default()
                            },
                        );
                        if let Some(ref tr) = tr_opt {
                            job.append(
                                &format!(" ({tr})"),
                                0.0,
                                egui::TextFormat {
                                    font_id: egui::FontId::proportional(11.0),
                                    color: TEXT_SECONDARY,
                                    ..Default::default()
                                },
                            );
                        }

                        let tag_resp = ui.add(
                            egui::Button::new(job)
                                .fill(BG_ELEVATED)
                                .stroke(Stroke::new(1.0, BORDER_LIGHT))
                                .rounding(Rounding::same(6.0)),
                        );
                        if tag_resp.clicked() {
                            let mods = ui.ctx().input(|i| i.modifiers);
                            let formatted = if tag.name.contains(' ')
                                || tag.name.contains('(')
                                || tag.name.contains(')')
                            {
                                format!("\"{}\"", tag.name)
                            } else {
                                tag.name.clone()
                            };
                            let cur = state.query_text.trim().to_owned();
                            state.query_text = if cur.is_empty() {
                                if mods.shift { format!("-{formatted}") } else { formatted }
                            } else if mods.shift {
                                format!("{cur} -{formatted}")
                            } else if mods.alt {
                                format!("({cur} OR {formatted})")
                            } else {
                                format!("{cur} {formatted}")
                            };
                            ctrl.close_viewer(state);
                            ctrl.load_feed(state, Some(FeedMode::Search), false, true);
                        }
                        let normalized = tag.name.trim().to_lowercase();
                        let is_bl = state.blacklisted_tags.contains(&normalized);
                        tag_resp.context_menu(|ui| {
                            let label = if is_bl {
                                format!("Remove #{} from Blacklist", tag.name)
                            } else {
                                format!("Add #{} to Blacklist", tag.name)
                            };
                            if ui.button(label).clicked() {
                                if is_bl {
                                    state.blacklisted_tags.retain(|t| t != &normalized);
                                    state.show_toast(format!("Removed #{} from blacklist", tag.name));
                                } else {
                                    state.blacklisted_tags.push(normalized.clone());
                                    state.show_toast(format!("Blacklisted #{}", tag.name));
                                }
                                ctrl.save_blacklist(state);
                                state.recompute_filtered();
                                ui.close_menu();
                            }
                            if ui.button("Copy tag").clicked() {
                                ui.ctx().copy_text(tag.name.clone());
                                state.show_toast(format!("Copied #{}", tag.name));
                                ui.close_menu();
                            }
                        });
                    }
                });
            });
        });
}

fn render_comments_drawer(ui: &mut egui::Ui, state: &mut UiState, ctrl: &Controller, height: f32) {
    egui::Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(276.0);
            ui.set_height(height - 24.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Comments").strong().size(13.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        state.viewer.show_comments = false;
                    }
                });
            });
            ui.separator();

            let (items, loading, error, has_more) = match state.viewer.comments {
                Some(ref c) => (c.items.clone(), c.loading, c.error.clone(), c.next_offset.is_some()),
                None => (Vec::new(), false, None, false),
            };

            egui::ScrollArea::vertical().id_salt("comments_scroll").show(ui, |ui| {
                if let Some(err) = error {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(err).color(ROSE_500).size(11.0));
                        if ui.small_button("Retry").clicked() {
                            ctrl.load_comments(state, false);
                        }
                    });
                }
                if items.is_empty() && loading {
                    ui.label(RichText::new("Loading comments...").color(TEXT_SECONDARY).size(12.0));
                } else if items.is_empty() {
                    ui.label(RichText::new("No comments yet.").color(TEXT_MUTED).size(12.0));
                } else {
                    for c in &items {
                        ui.label(RichText::new(&c.user_name).strong().size(11.5).color(SKY_400));
                        let body = c.comment.trim();
                        if body.is_empty() {
                            let label = if c.stamp_url.is_some() {
                                "[Sticker]"
                            } else {
                                "[Sticker / Icon]"
                            };
                            ui.label(RichText::new(label).italics().size(11.5).color(TEXT_MUTED));
                        } else {
                            ui.label(RichText::new(body).size(12.0).color(TEXT_PRIMARY));
                        }
                        ui.add_space(6.0);
                        ui.separator();
                    }
                    if has_more && !loading && ui.button("Load more").clicked() {
                        ctrl.load_comments(state, true);
                    }
                }
            });
        });
}

fn viewer_prev(state: &mut UiState, ctrl: &Controller, art: &Artwork) {
    if state.viewer.current_page > 0 {
        state.viewer.current_page -= 1;
        state.viewer.scale = 1.0;
        state.viewer.pan = Vec2::ZERO;
        return;
    }
    if let Some(idx) = state.filtered_artworks.iter().position(|a| a.id == art.id) {
        if idx > 0 {
            let prev = state.filtered_artworks[idx - 1].clone();
            ctrl.open_artwork(state, prev, 0, false, None);
        }
    }
}

fn viewer_next(state: &mut UiState, ctrl: &Controller, art: &Artwork) {
    if state.viewer.current_page + 1 < art.page_count as usize {
        state.viewer.current_page += 1;
        state.viewer.scale = 1.0;
        state.viewer.pan = Vec2::ZERO;
        return;
    }
    if !state.viewer.queue.is_empty() {
        let next = state.viewer.queue.remove(0);
        ctrl.open_artwork(state, next, 0, true, None);
        return;
    }
    if let Some(idx) = state.filtered_artworks.iter().position(|a| a.id == art.id) {
        if idx + 1 < state.filtered_artworks.len() {
            let next = state.filtered_artworks[idx + 1].clone();
            ctrl.open_artwork(state, next, 0, false, None);
        }
    }
}

fn load_more_related(state: &mut UiState, ctrl: &Controller) {
    let next_target = {
        let Some(ref mut rel) = state.viewer.related else {
            return;
        };
        if rel.loading || rel.exhausted {
            return;
        }
        if let Some(off) = rel.next_offset.clone() {
            Some((rel.seed_illust_id, Some(off)))
        } else if let Some(next_seed) = pick_next_related_seed(rel, state.viewer.active_artwork.as_ref()) {
            rel.used_seeds.insert(next_seed);
            rel.seed_illust_id = next_seed;
            Some((next_seed, None))
        } else {
            rel.exhausted = true;
            None
        }
    };
    if let Some((target_id, off)) = next_target {
        ctrl.load_related(state, target_id, off, true);
    }
}
