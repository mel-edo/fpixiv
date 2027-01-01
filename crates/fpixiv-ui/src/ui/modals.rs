use std::sync::Arc;

use egui::{Align2, Color32, Pos2, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use fpixiv_core::models::SizeTier;

use crate::controller::Controller;
use crate::state::{AppEvent, UiState};
use crate::textures::TextureManager;
use crate::theme::{
    BG_BASE, BG_ELEVATED, BG_SURFACE, BORDER, BORDER_LIGHT, EMERALD_400, ROSE_500, SKY_400,
    SKY_500, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::ui::icons::{paint_close_x, paint_split_row};

pub fn render_up_next_queue(
    ctx: &egui::Context,
    state: &mut UiState,
    ctrl: &Controller,
    textures: &mut TextureManager,
) {
    if state.viewer.queue.is_empty() {
        return;
    }

    let area_id = egui::Id::new("up_next_queue_area");
    let prev_hovered = ctx.data_mut(|d| d.get_temp::<bool>(area_id).unwrap_or(false));
    let anim_t = ctx.animate_bool_with_time(area_id.with("anim"), prev_hovered, 0.18);
    let ease = 1.0 - (1.0 - anim_t).powi(3);

    let mut open_idx = None;
    let mut remove_idx = None;
    let mut clear_queue = false;
    let mut hover_rect: Option<Rect> = None;
    let mut hover_layer: Option<egui::LayerId> = None;

    let count = state.viewer.queue.len();

    // Render collapsed view fading out
    let collapsed_alpha = 1.0 - ease;
    if collapsed_alpha > 0.01 {
        let cols = count.min(2) as f32;
        let box_w = (cols * 40.0 + (cols - 1.0).max(0.0) * 6.0).max(116.0);
        let interactive = collapsed_alpha >= 0.5;
        let resp = render_queue_panel(
            ctx,
            area_id.with("collapsed"),
            state,
            textures,
            collapsed_alpha,
            40.0,
            6.0,
            2,
            count.min(2),
            box_w,
            40.0,
            false,
            interactive,
            &mut open_idx,
            &mut remove_idx,
            &mut clear_queue,
        );
        if interactive {
            hover_rect = Some(resp.rect);
            hover_layer = Some(resp.layer_id);
        }
    }

    // Render expanded view fading in
    if ease > 0.01 {
        let cols_f = count.min(3).max(2) as f32;
        let nat_w = (cols_f * 64.0 + (cols_f - 1.0).max(0.0) * 8.0).max(140.0);
        let rows = ((count as f32 / 3.0).ceil()).clamp(1.0, 2.0);
        let nat_h = rows * 64.0 + (rows - 1.0) * 8.0;

        let lock_id = area_id.with("locked_size");
        let (box_w, box_h) = if prev_hovered {
            let (lw, lh) = ctx.data_mut(|d| d.get_temp::<(f32, f32)>(lock_id).unwrap_or((nat_w, nat_h)));
            let locked = (nat_w.max(lw), nat_h.max(lh));
            ctx.data_mut(|d| d.insert_temp(lock_id, locked));
            locked
        } else {
            (nat_w, nat_h)
        };

        let interactive = ease >= 0.5;
        let resp = render_queue_panel(
            ctx,
            area_id.with("expanded"),
            state,
            textures,
            ease,
            64.0,
            8.0,
            3,
            count,
            box_w,
            box_h,
            count > 6,
            interactive,
            &mut open_idx,
            &mut remove_idx,
            &mut clear_queue,
        );
        if interactive {
            hover_rect = Some(resp.rect);
            hover_layer = Some(resp.layer_id);
        }
    } else if !prev_hovered {
        ctx.data_mut(|d| d.remove::<(f32, f32)>(area_id.with("locked_size")));
    }

    if clear_queue {
        state.viewer.queue.clear();
    } else if let Some(i) = remove_idx {
        state.viewer.queue.remove(i);
    } else if let Some(i) = open_idx {
        let art = state.viewer.queue.remove(i);
        ctrl.open_artwork(state, art, 0, true, None);
    }

    let now_hovered = match (hover_layer, hover_rect) {
        (Some(layer), Some(rect)) => ctx.rect_contains_pointer(layer, rect.expand(6.0)),
        _ => false,
    };
    if now_hovered != prev_hovered {
        ctx.data_mut(|d| d.insert_temp(area_id, now_hovered));
        ctx.request_repaint();
    }
}

#[allow(clippy::too_many_arguments)]
fn render_queue_panel(
    ctx: &egui::Context,
    id: egui::Id,
    state: &UiState,
    textures: &mut TextureManager,
    alpha: f32,
    thumb: f32,
    gap: f32,
    cols: usize,
    visible_limit: usize,
    box_w: f32,
    box_h: f32,
    show_scrollbar: bool,
    interactive: bool,
    open_idx: &mut Option<usize>,
    remove_idx: &mut Option<usize>,
    clear_queue: &mut bool,
) -> egui::Response {
    let area_resp = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
        .interactable(interactive)
        .show(ctx, |ui| {
            ui.multiply_opacity(alpha);
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(18, 18, 18, 242))
                .stroke(Stroke::new(1.0, BORDER_LIGHT))
                .rounding(Rounding::same(10.0))
                .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                .shadow(egui::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 18.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(
                        0,
                        0,
                        0,
                        (150.0 * alpha).round() as u8,
                    ),
                })
                .show(ui, |ui| {
                    ui.set_width(box_w);
                    ui.set_max_width(box_w);

                    egui::ScrollArea::vertical()
                        .id_salt(id.with("scroll"))
                        .max_width(box_w)
                        .max_height(box_h)
                        .scroll_bar_visibility(if show_scrollbar {
                            egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                        } else {
                            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
                        })
                        .show(ui, |ui| {
                            ui.set_width(box_w);
                            ui.set_min_height(box_h);
                            for row_start in (0..visible_limit).step_by(cols) {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = gap;
                                    let row_end = (row_start + cols).min(visible_limit);
                                    for idx in row_start..row_end {
                                        let art = &state.viewer.queue[idx];
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(thumb, thumb),
                                            if interactive {
                                                Sense::click()
                                            } else {
                                                Sense::hover()
                                            },
                                        );
                                        ui.painter().rect(
                                            rect,
                                            Rounding::same(6.0),
                                            BG_BASE,
                                            Stroke::new(1.0, BORDER),
                                        );
                                        if let Some(p0) = art.pages.first() {
                                            let url = if !p0.square_medium.is_empty() {
                                                &p0.square_medium
                                            } else {
                                                &p0.medium
                                            };
                                            if let Some((tex_id, _, fade)) = textures.get_or_request(
                                                ctx,
                                                art.id,
                                                0,
                                                SizeTier::SquareMedium,
                                                url,
                                            ) {
                                                ui.painter().image(
                                                    tex_id,
                                                    rect.shrink(1.0),
                                                    Rect::from_min_max(
                                                        Pos2::ZERO,
                                                        Pos2::new(1.0, 1.0),
                                                    ),
                                                    Color32::from_rgba_unmultiplied(
                                                        255,
                                                        255,
                                                        255,
                                                        (fade * alpha * 255.0).round() as u8,
                                                    ),
                                                );
                                            }
                                        }

                                        if interactive {
                                            let thumb_hovered =
                                                resp.hovered() || ui.rect_contains_pointer(rect);
                                            if thumb_hovered {
                                                let rm_center = Pos2::new(
                                                    rect.max.x - 9.0,
                                                    rect.min.y + 9.0,
                                                );
                                                let rm_rect = Rect::from_center_size(
                                                    rm_center,
                                                    Vec2::splat(16.0),
                                                );
                                                let rm_resp = ui.interact(
                                                    rm_rect,
                                                    ui.id().with(("queue_rm", art.id)),
                                                    Sense::click(),
                                                );
                                                ui.painter().circle_filled(
                                                    rm_center,
                                                    7.5,
                                                    if rm_resp.hovered() {
                                                        ROSE_500
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(
                                                            10, 10, 10, 220,
                                                        )
                                                    },
                                                );
                                                paint_close_x(
                                                    ui.painter(),
                                                    rm_center,
                                                    3.0,
                                                    Color32::WHITE,
                                                );
                                                ctx.set_cursor_icon(
                                                    egui::CursorIcon::PointingHand,
                                                );
                                                if rm_resp.clicked() {
                                                    *remove_idx = Some(idx);
                                                } else if resp.clicked() {
                                                    *open_idx = Some(idx);
                                                }
                                            } else if resp.clicked() {
                                                *open_idx = Some(idx);
                                            }
                                            resp.on_hover_text(&art.title);
                                        }
                                    }
                                });
                                if row_start + cols < visible_limit {
                                    ui.add_space(gap);
                                }
                            }
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Up Next ({})", state.viewer.queue.len()))
                                .strong()
                                .size(11.5)
                                .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if interactive
                                && ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Clear")
                                                .size(11.0)
                                                .color(TEXT_SECONDARY),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .stroke(Stroke::NONE),
                                    )
                                    .clicked()
                            {
                                *clear_queue = true;
                            }
                        });
                    });
                });
        });

    area_resp.response
}

fn render_modal_scrim(ctx: &egui::Context, id: &str, open: &mut bool, allow_escape: bool) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_exact_size(screen.size(), Sense::click()).1;
            ui.painter().rect_filled(
                screen,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 200),
            );
            if resp.clicked() || (allow_escape && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
                *open = false;
            }
        });
}

fn render_modal_shell(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    width: f32,
    approx_height: f32,
    open: &mut bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    let screen = ctx.screen_rect();
    let pos = Pos2::new(
        (screen.center().x - width * 0.5).max(12.0),
        (screen.center().y - approx_height * 0.5).max(24.0),
    );
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ctx, |ui| {
            ui.set_max_width(width + 44.0);
            egui::Frame::none()
                .fill(BG_SURFACE)
                .stroke(Stroke::new(1.0, BORDER))
                .rounding(Rounding::same(14.0))
                .shadow(egui::Shadow {
                    offset: Vec2::new(0.0, 16.0),
                    blur: 36.0,
                    spread: 0.0,
                    color: Color32::from_rgba_unmultiplied(0, 0, 0, 180),
                })
                .inner_margin(22.0)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.set_max_width(width);
                    // Header (bounded height so right_to_left never stretches to stale Area height)
                    ui.allocate_ui(Vec2::new(width, 26.0), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).strong().size(17.0).color(Color32::WHITE));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let (close_rect, close_resp) =
                                    ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                                if close_resp.hovered() {
                                    ui.painter().rect_filled(
                                        close_rect,
                                        Rounding::same(6.0),
                                        Color32::from_rgba_unmultiplied(239, 68, 68, 40),
                                    );
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                let col = if close_resp.hovered() {
                                    ROSE_500
                                } else {
                                    TEXT_SECONDARY
                                };
                                paint_close_x(ui.painter(), close_rect.center(), 4.5, col);
                                if close_resp.clicked() {
                                    *open = false;
                                }
                            });
                        });
                    });
                    ui.add_space(14.0);
                    body(ui);
                });
        });
}

/// Sleek modern range slider (no ugly DragValue box).
fn custom_slider(ui: &mut egui::Ui, value: &mut f32, min: f32, max: f32, step: f32) -> bool {
    let w = ui.available_width().max(120.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 20.0), Sense::click_and_drag());
    let mut changed = false;

    if (resp.dragged() || resp.clicked()) && resp.interact_pointer_pos().is_some() {
        let px = resp.interact_pointer_pos().unwrap().x;
        let t = ((px - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
        let raw = min + t * (max - min);
        let snapped = ((raw - min) / step).round() * step + min;
        let clamped = snapped.clamp(min, max);
        if (clamped - *value).abs() > 0.001 {
            *value = clamped;
            changed = true;
        }
    }

    let t = ((*value - min) / (max - min).max(0.001)).clamp(0.0, 1.0);
    let track_h = 5.0;
    let track_rect = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), track_h));
    ui.painter()
        .rect_filled(track_rect, Rounding::same(2.5), BG_ELEVATED);

    let fill_rect = Rect::from_min_size(
        track_rect.min,
        Vec2::new(track_rect.width() * t, track_h),
    );
    ui.painter()
        .rect_filled(fill_rect, Rounding::same(2.5), SKY_500);

    let knob_x = track_rect.min.x + track_rect.width() * t;
    let knob_r = if resp.hovered() || resp.dragged() { 7.5 } else { 6.5 };
    ui.painter().circle(
        Pos2::new(knob_x, rect.center().y),
        knob_r,
        SKY_400,
        Stroke::new(2.0, Color32::WHITE),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

fn full_width_button(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    enabled: bool,
) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w, 34.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let bg = if !enabled {
        fill.gamma_multiply(0.5)
    } else if resp.hovered() {
        fill.gamma_multiply(1.12)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, Rounding::same(8.0), bg);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(12.5),
        Color32::WHITE,
    );
    if enabled && resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    enabled && resp.clicked()
}

fn clipped_singleline_input(
    ui: &mut egui::Ui,
    id: &str,
    text: &mut String,
    width: f32,
    password: bool,
) {
    let inner_w = (width - 16.0).max(80.0);
    egui::Frame::none()
        .fill(BG_BASE)
        .stroke(Stroke::new(1.0, BORDER_LIGHT))
        .rounding(Rounding::same(7.0))
        .inner_margin(egui::Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            ui.set_min_width(inner_w);
            ui.set_max_width(inner_w);
            egui::ScrollArea::horizontal()
                .id_salt(id)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .max_width(inner_w)
                .show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .password(password)
                            .frame(false)
                            .clip_text(true)
                            .desired_width(inner_w),
                    );
                });
        });
}

pub fn render_auth_modal(ctx: &egui::Context, state: &mut UiState, ctrl: &Controller) {
    if !state.auth_open {
        return;
    }

    let mut open = state.auth_open;
    let is_logged_in =
        state.auth_status.is_authenticated || state.auth_status.has_refresh_token;
    let approx_h = if is_logged_in {
        150.0
    } else if state.auth_advanced_open {
        420.0
    } else {
        210.0
    };
    render_modal_scrim(ctx, "auth_modal_scrim", &mut open, true);
    render_modal_shell(ctx, "auth_modal_card", "Pixiv Account", 400.0, approx_h, &mut open, |ui| {
        ui.label(
            RichText::new(if state.auth_status.is_authenticated {
                format!(
                    "Signed in as {} (ID {})",
                    state.auth_status.user_name.as_deref().unwrap_or("Pixiv"),
                    state.auth_status.user_id.unwrap_or(0)
                )
            } else if state.auth_status.has_refresh_token {
                "Signed in (OAuth refresh token saved in keyring).".to_owned()
            } else {
                "Sign in with your Pixiv account to start browsing.".to_owned()
            })
            .size(12.5)
            .color(if is_logged_in { EMERALD_400 } else { TEXT_SECONDARY }),
        );

        if let Some(ref err) = state.auth_error {
            ui.add_space(8.0);
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(244, 63, 94, 25))
                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(244, 63, 94, 90)))
                .rounding(Rounding::same(8.0))
                .inner_margin(8.0)
                .show(ui, |ui| {
                    ui.label(RichText::new(err).size(11.5).color(ROSE_500));
                });
        }

        ui.add_space(14.0);
        if is_logged_in {
            if full_width_button(ui, "Log Out", ROSE_500, !state.auth_loading) {
                ctrl.clear_credentials(state);
            }
        } else {
            if full_width_button(ui, "Open Pixiv Login in Browser", SKY_500, true) {
                ctrl.start_pkce_login();
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(6.0);

            let adv_label = if state.auth_advanced_open {
                "Advanced (Manual Code / Token)  v"
            } else {
                "Advanced (Manual Code / Token)  >"
            };
            if ui
                .add(
                    egui::Button::new(RichText::new(adv_label).size(12.0).color(TEXT_SECONDARY))
                        .fill(Color32::TRANSPARENT)
                        .stroke(Stroke::NONE),
                )
                .clicked()
            {
                state.auth_advanced_open = !state.auth_advanced_open;
            }

            if state.auth_advanced_open {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Paste redirect URL (pixiv://account/login?code=...) or raw code:")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let input_w = (ui.available_width() - 88.0).max(120.0);
                    clipped_singleline_input(
                        ui,
                        "pkce_code_scroll",
                        &mut state.pkce_code_input,
                        input_w,
                        false,
                    );
                    if ui
                        .add_enabled(
                            !state.auth_loading,
                            egui::Button::new(RichText::new("Complete").size(12.0).color(Color32::WHITE))
                                .fill(SKY_500)
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(7.0))
                                .min_size(Vec2::new(80.0, 28.0)),
                        )
                        .clicked()
                        && !state.pkce_code_input.trim().is_empty()
                    {
                        let code = state.pkce_code_input.clone();
                        state.pkce_code_input.clear();
                        ctrl.complete_pkce_login(state, code);
                    }
                });

                ui.add_space(10.0);
                ui.label(RichText::new("Refresh Token").size(11.0).color(TEXT_MUTED));
                let full_w = ui.available_width();
                clipped_singleline_input(
                    ui,
                    "refresh_token_scroll",
                    &mut state.refresh_token_input,
                    full_w,
                    true,
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PHPSESSID (optional)").size(11.0).color(TEXT_MUTED));
                    if state.auth_status.has_phpsessid {
                        ui.label(RichText::new("Saved").size(10.5).color(EMERALD_400));
                    }
                });
                clipped_singleline_input(
                    ui,
                    "phpsessid_scroll",
                    &mut state.phpsessid_input,
                    full_w,
                    true,
                );

                ui.add_space(10.0);
                if full_width_button(ui, "Save Credentials", SKY_500, !state.auth_loading) {
                    let rt = (!state.refresh_token_input.trim().is_empty())
                        .then(|| state.refresh_token_input.clone());
                    let php = (!state.phpsessid_input.trim().is_empty())
                        .then(|| state.phpsessid_input.clone());
                    state.refresh_token_input.clear();
                    state.phpsessid_input.clear();
                    ctrl.save_credentials(state, rt, php);
                }
            }
        }
    });

    state.auth_open = open;
}

pub fn render_settings_modal(ctx: &egui::Context, state: &mut UiState, ctrl: &Controller) {
    if !state.settings_open {
        return;
    }

    let mut open = state.settings_open;
    let mut close_requested = false;
    let approx_h = if state.settings_nerd_open { 520.0 } else { 300.0 };
    let bl_popup_open =
        state.bl_open && (!state.bl_suggestions.is_empty() || !state.bl_related.is_empty());
    render_modal_scrim(ctx, "settings_modal_scrim", &mut open, !bl_popup_open);
    render_modal_shell(ctx, "settings_modal_card", "Settings", 410.0, approx_h, &mut open, |ui| {
        // Interface Zoom
        ui.horizontal(|ui| {
            ui.label(RichText::new("INTERFACE ZOOM").size(11.0).color(TEXT_SECONDARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if (state.ui_zoom - 100.0).abs() > 0.5
                    && ui
                        .add(
                            egui::Button::new(RichText::new("Reset").size(11.0).color(TEXT_SECONDARY))
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                {
                    state.ui_zoom = 100.0;
                    ctrl.save_ui_zoom(100.0);
                }
                ui.label(
                    RichText::new(format!("{}%", state.ui_zoom as i32))
                        .monospace()
                        .size(12.0)
                        .color(SKY_400),
                );
            });
        });
        ui.add_space(4.0);
        if custom_slider(ui, &mut state.ui_zoom, 75.0, 150.0, 5.0) {
            ctrl.save_ui_zoom(state.ui_zoom);
        }
        ui.label(
            RichText::new("Shortcut: Ctrl + = / Ctrl + - / Ctrl + 0")
                .size(10.5)
                .color(TEXT_MUTED),
        );

        ui.add_space(16.0);
        // Blacklisted Tags
        ui.label(RichText::new("BLACKLISTED TAGS").size(11.0).color(TEXT_SECONDARY));
        ui.label(
            RichText::new("Artworks with these tags (English or Japanese) are always hidden.")
                .size(11.0)
                .color(TEXT_MUTED),
        );
        ui.add_space(6.0);

        let bl_total = state.bl_suggestions.len() + state.bl_related.len();
        let bl_visible = state.bl_open && bl_total > 0;
        let mut bl_pick_idx: Option<usize> = None;
        if bl_visible {
            ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown) {
                    state.bl_idx = if state.bl_idx + 1 >= bl_total as i32 {
                        0
                    } else {
                        state.bl_idx + 1
                    };
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp) {
                    state.bl_idx = if state.bl_idx <= 0 {
                        bl_total as i32 - 1
                    } else {
                        state.bl_idx - 1
                    };
                } else if state.bl_idx >= 0
                    && i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
                {
                    bl_pick_idx = Some(state.bl_idx as usize);
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    state.bl_open = false;
                    state.bl_idx = -1;
                }
            });
        }
        if let Some(idx) = bl_pick_idx {
            let picked = if idx < state.bl_suggestions.len() {
                Some(state.bl_suggestions[idx].name.clone())
            } else {
                state
                    .bl_related
                    .get(idx - state.bl_suggestions.len())
                    .map(|t| t.name.clone())
            };
            if let Some(name) = picked {
                let t = name.to_lowercase();
                if !state.blacklisted_tags.contains(&t) {
                    state.blacklisted_tags.push(t);
                    ctrl.save_blacklist(state);
                    state.recompute_filtered();
                }
                state.bl_input.clear();
                state.bl_open = false;
                state.bl_idx = -1;
            }
        }

        let mut bl_anchor_rect = Rect::NOTHING;
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 62.0).max(140.0);
            let inner_w = (input_w - 16.0).max(120.0);
            let mut enter_add = false;
            let frame = egui::Frame::none()
                .fill(BG_BASE)
                .stroke(Stroke::new(1.0, BORDER_LIGHT))
                .rounding(Rounding::same(7.0))
                .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                .show(ui, |ui| {
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);
                    egui::ScrollArea::horizontal()
                        .id_salt("bl_input_scroll")
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                        .max_width(inner_w)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut state.bl_input)
                                    .frame(false)
                                    .clip_text(true)
                                    .desired_width(inner_w)
                                    .hint_text("e.g. gore, ai_generated, R-18G"),
                            )
                        })
                        .inner
                });
            bl_anchor_rect = frame.response.rect;
            let resp = frame.inner;
            if resp.changed() {
                let word = state.bl_input.clone();
                ctrl.trigger_autocomplete(state, &word, true);
            }
            if resp.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                enter_add = true;
            }
            let add_clicked = ui
                .add(
                    egui::Button::new(RichText::new("Add").size(12.0).color(Color32::WHITE))
                        .fill(SKY_500)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(7.0))
                        .min_size(Vec2::new(54.0, 28.0)),
                )
                .clicked();
            if (add_clicked || enter_add) && !state.bl_input.trim().is_empty() {
                let tag = state.bl_input.trim().to_lowercase();
                if !state.blacklisted_tags.contains(&tag) {
                    state.blacklisted_tags.push(tag);
                    ctrl.save_blacklist(state);
                    state.recompute_filtered();
                }
                state.bl_input.clear();
                state.bl_open = false;
            }
        });

        // Render blacklist suggestions as a floating overlay so Settings never resizes
        if state.bl_open
            && bl_anchor_rect != Rect::NOTHING
            && (!state.bl_suggestions.is_empty() || !state.bl_related.is_empty())
        {
            let popup_pos = Pos2::new(bl_anchor_rect.min.x, bl_anchor_rect.max.y + 6.0);
            let popup_w = (bl_anchor_rect.width() - 12.0).max(200.0);
            let max_popup_h = (ctx.screen_rect().max.y - popup_pos.y - 20.0).clamp(110.0, 240.0);
            egui::Area::new(egui::Id::new("blacklist_ac_popup"))
                .order(egui::Order::Tooltip)
                .constrain(false)
                .fixed_pos(popup_pos)
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(BG_SURFACE)
                        .stroke(Stroke::new(1.0, BORDER_LIGHT))
                        .rounding(Rounding::same(7.0))
                        .inner_margin(6.0)
                        .shadow(egui::Shadow {
                            offset: Vec2::new(0.0, 6.0),
                            blur: 16.0,
                            spread: 0.0,
                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 160),
                        })
                        .show(ui, |ui| {
                            ui.set_width(popup_w);
                            egui::ScrollArea::vertical()
                                .id_salt("blacklist_ac_scroll")
                                .max_height(max_popup_h)
                                .show(ui, |ui| {
                                    let mut row_i = 0i32;
                                    for tag in state.bl_suggestions.clone() {
                                        let selected = state.bl_idx == row_i;
                                        let (row_rect, row_resp) = ui.allocate_exact_size(
                                            Vec2::new(popup_w, 24.0),
                                            Sense::click(),
                                        );
                                        if selected || row_resp.hovered() {
                                            ui.painter().rect_filled(
                                                row_rect,
                                                Rounding::same(4.0),
                                                Color32::from_rgba_unmultiplied(14, 165, 233, 50),
                                            );
                                            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        paint_split_row(
                                            ui.painter(),
                                            row_rect,
                                            6.0,
                                            &format!("#{}", tag.name),
                                            SKY_400,
                                            tag.translated_name.as_deref(),
                                            TEXT_SECONDARY,
                                            11.5,
                                        );
                                        if row_resp.clicked() {
                                            let t = tag.name.to_lowercase();
                                            if !state.blacklisted_tags.contains(&t) {
                                                state.blacklisted_tags.push(t);
                                                ctrl.save_blacklist(state);
                                                state.recompute_filtered();
                                            }
                                            state.bl_input.clear();
                                            state.bl_open = false;
                                            state.bl_idx = -1;
                                        }
                                        row_i += 1;
                                    }

                                    if !state.bl_related.is_empty() {
                                        ui.add_space(2.0);
                                        ui.separator();
                                        ui.label(RichText::new("RELATED").size(10.0).color(TEXT_MUTED));
                                        for rel in state.bl_related.clone() {
                                            let selected = state.bl_idx == row_i;
                                            let (row_rect, row_resp) = ui.allocate_exact_size(
                                                Vec2::new(popup_w, 24.0),
                                                Sense::click(),
                                            );
                                            if selected || row_resp.hovered() {
                                                ui.painter().rect_filled(
                                                    row_rect,
                                                    Rounding::same(4.0),
                                                    Color32::from_rgba_unmultiplied(14, 165, 233, 50),
                                                );
                                                ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                            }
                                            paint_split_row(
                                                ui.painter(),
                                                row_rect,
                                                6.0,
                                                &format!("#{}", rel.name),
                                                crate::theme::INDIGO_300,
                                                rel.translated_name.as_deref(),
                                                TEXT_SECONDARY,
                                                11.5,
                                            );
                                            if row_resp.clicked() {
                                                let t = rel.name.to_lowercase();
                                                if !state.blacklisted_tags.contains(&t) {
                                                    state.blacklisted_tags.push(t);
                                                    ctrl.save_blacklist(state);
                                                    state.recompute_filtered();
                                                }
                                                state.bl_input.clear();
                                                state.bl_open = false;
                                                state.bl_idx = -1;
                                            }
                                            row_i += 1;
                                        }
                                    }
                                });
                        });
                });
        }

        ui.add_space(6.0);
        if state.blacklisted_tags.is_empty() {
            ui.label(RichText::new("No blacklisted tags yet.").size(11.0).color(TEXT_MUTED));
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                let mut remove_tag = None;
                for tag in &state.blacklisted_tags {
                    egui::Frame::none()
                        .fill(BG_BASE)
                        .stroke(Stroke::new(1.0, BORDER))
                        .rounding(Rounding::same(6.0))
                        .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                ui.label(RichText::new(tag).size(11.5).color(TEXT_PRIMARY));
                                let (x_rect, x_resp) =
                                    ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
                                ui.painter().circle_filled(
                                    x_rect.center(),
                                    9.0,
                                    if x_resp.hovered() {
                                        Color32::from_rgba_unmultiplied(244, 63, 94, 45)
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
                                    },
                                );
                                paint_close_x(
                                    ui.painter(),
                                    x_rect.center(),
                                    3.2,
                                    if x_resp.hovered() {
                                        ROSE_500
                                    } else {
                                        TEXT_SECONDARY
                                    },
                                );
                                if x_resp.hovered() {
                                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if x_resp.on_hover_text("Remove tag").clicked() {
                                    remove_tag = Some(tag.clone());
                                }
                            });
                        });
                }
                if let Some(rm) = remove_tag {
                    state.blacklisted_tags.retain(|t| t != &rm);
                    ctrl.save_blacklist(state);
                    state.recompute_filtered();
                }
            });
        }

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(6.0);

        // Collapsible Nerd Settings (using clean ASCII chevron, no missing glyph boxes)
        let nerd_label = if state.settings_nerd_open {
            "Nerd Settings (Cache & Prefetch)  v"
        } else {
            "Nerd Settings (Cache & Prefetch)  >"
        };
        if ui
            .add(
                egui::Button::new(RichText::new(nerd_label).size(12.0).color(TEXT_SECONDARY))
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE),
            )
            .clicked()
        {
            state.settings_nerd_open = !state.settings_nerd_open;
        }

        if state.settings_nerd_open {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Prefetch Concurrency").size(12.0).color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} streams", state.prefetch_concurrency))
                            .monospace()
                            .size(12.0)
                            .color(SKY_400),
                    );
                });
            });
            let mut conc = state.prefetch_concurrency as f32;
            if custom_slider(ui, &mut conc, 2.0, 8.0, 1.0) {
                let c = conc as usize;
                state.prefetch_concurrency = c;
                ctrl.core.prefetcher.set_concurrency(c);
                let _ = ctrl.core.presets.set_setting("prefetch_concurrency", &c.to_string());
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Disk Cache Limit (L2)").size(12.0).color(TEXT_PRIMARY));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{} GiB", state.l2_max_gib))
                            .monospace()
                            .size(12.0)
                            .color(SKY_400),
                    );
                });
            });
            ui.add_space(4.0);
            ui.columns(3, |cols| {
                for (col_idx, gib) in [1u64, 2, 5].into_iter().enumerate() {
                    let active = state.l2_max_gib == gib;
                    if cols[col_idx]
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{gib} GiB"))
                                    .monospace()
                                    .size(12.0)
                                    .color(if active { SKY_400 } else { TEXT_SECONDARY }),
                            )
                            .fill(if active {
                                Color32::from_rgba_unmultiplied(14, 165, 233, 35)
                            } else {
                                BG_BASE
                            })
                            .stroke(Stroke::new(1.0, if active { SKY_500 } else { BORDER_LIGHT }))
                            .rounding(Rounding::same(7.0))
                            .min_size(Vec2::new(cols[col_idx].available_width(), 28.0)),
                        )
                        .clicked()
                    {
                        state.l2_max_gib = gib;
                        let bytes = gib * 1024 * 1024 * 1024;
                        ctrl.core.proxy.cache.l2.set_max_bytes(bytes);
                        let _ = ctrl.core.presets.set_setting("l2_max_bytes", &bytes.to_string());
                        let core = Arc::clone(&ctrl.core);
                        let tx = ctrl.tx.clone();
                        ctrl.runtime.spawn(async move {
                            let res = core.proxy.cache.l2.evict_if_needed().await.map_err(|e| e.to_string());
                            let _ = tx.send(AppEvent::CacheEvicted(res));
                        });
                    }
                }
            });

            ui.add_space(10.0);
            let l1_entries = ctrl.core.proxy.cache.l1.entry_count();
            let l1_mib = ctrl.core.proxy.cache.l1.weighted_size() as f64 / (1024.0 * 1024.0);
            let l2_mib = ctrl.core.proxy.cache.l2.total_bytes().unwrap_or(0) as f64 / (1024.0 * 1024.0);

            egui::Frame::none()
                .fill(BG_BASE)
                .stroke(Stroke::new(1.0, BORDER))
                .rounding(Rounding::same(8.0))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.label(RichText::new("Two-Tier Cache Usage").size(11.5).color(TEXT_PRIMARY));
                    ui.add_space(6.0);
                    ui.columns(3, |cols| {
                        cols[0].label(RichText::new("L1 Items").size(10.0).color(TEXT_MUTED));
                        cols[0].label(RichText::new(format!("{l1_entries}")).monospace().size(12.0));

                        cols[1].label(RichText::new("L1 Memory").size(10.0).color(TEXT_MUTED));
                        cols[1].label(RichText::new(format!("{l1_mib:.2} MiB")).monospace().size(12.0));

                        cols[2].label(RichText::new("L2 Disk").size(10.0).color(TEXT_MUTED));
                        cols[2].label(RichText::new(format!("{l2_mib:.2} MiB")).monospace().size(12.0));
                    });
                });

            if let Some(ref msg) = state.settings_status_msg {
                ui.add_space(6.0);
                ui.label(RichText::new(msg).size(11.5).color(EMERALD_400));
            }

            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("Clear L1 & Run L2 Eviction").size(12.0).color(TEXT_PRIMARY))
                        .fill(BG_BASE)
                        .stroke(Stroke::new(1.0, BORDER_LIGHT))
                        .rounding(Rounding::same(7.0))
                        .min_size(Vec2::new(ui.available_width(), 30.0)),
                )
                .clicked()
            {
                ctrl.core.proxy.cache.l1.invalidate_all();
                let core = Arc::clone(&ctrl.core);
                let tx = ctrl.tx.clone();
                ctrl.runtime.spawn(async move {
                    let res = core.proxy.cache.l2.evict_if_needed().await.map_err(|e| e.to_string());
                    let _ = tx.send(AppEvent::CacheEvicted(res));
                });
            }
        }

        ui.add_space(16.0);
        ui.allocate_ui(Vec2::new(ui.available_width(), 32.0), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(RichText::new("Done").size(12.0).color(Color32::WHITE))
                            .fill(SKY_500)
                            .stroke(Stroke::NONE)
                            .rounding(Rounding::same(7.0))
                            .min_size(Vec2::new(72.0, 30.0)),
                    )
                    .clicked()
                {
                    close_requested = true;
                }
            });
        });
    });

    if close_requested {
        open = false;
    }
    state.settings_open = open;
}

pub fn render_shortcuts_modal(ctx: &egui::Context, state: &mut UiState) {
    if !state.shortcuts_open {
        return;
    }

    let mut open = state.shortcuts_open;
    render_modal_scrim(ctx, "shortcuts_modal_scrim", &mut open, true);
    render_modal_shell(
        ctx,
        "shortcuts_modal_card",
        "Keyboard & Mouse Shortcuts",
        820.0,
        390.0,
        &mut open,
        |ui| {
            let draw_section = |ui: &mut egui::Ui, title: &str, rows: &[(&str, &str)]| {
                ui.label(RichText::new(title).size(11.0).strong().color(SKY_400));
                ui.add_space(6.0);
                for (keys, desc) in rows {
                    ui.horizontal(|ui| {
                        ui.allocate_ui(Vec2::new(172.0, 22.0), |ui| {
                            egui::Frame::none()
                                .fill(BG_BASE)
                                .stroke(Stroke::new(1.0, BORDER))
                                .rounding(Rounding::same(5.0))
                                .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(*keys)
                                            .size(11.0)
                                            .monospace()
                                            .color(TEXT_PRIMARY),
                                    );
                                });
                        });
                        ui.label(RichText::new(*desc).size(12.0).color(TEXT_SECONDARY));
                    });
                    ui.add_space(3.0);
                }
            };

            ui.columns(2, |cols| {
                cols[0].vertical(|ui| {
                    draw_section(
                        ui,
                        "FEED & GLOBAL",
                        &[
                            ("/  or  Ctrl+K", "Focus search bar"),
                            ("↑ / ↓  (Search)", "Navigate suggestions / history"),
                            ("Delete  (History)", "Remove highlighted recent search"),
                            ("Ctrl+R / Cmd+R", "Clear search & refresh feed"),
                            ("Ctrl+ = / - / 0", "Adjust UI zoom (75%–150%)"),
                            ("Ctrl+Click / Middle Click", "Add artwork to Up Next queue"),
                            ("Right-Click Card", "Quick actions (Queue, Copy, Save)"),
                        ],
                    );
                });

                cols[1].vertical(|ui| {
                    draw_section(
                        ui,
                        "VIEWER",
                        &[
                            ("← / →  or  A / D", "Previous / Next page or artwork"),
                            ("↑ / ↓", "Scroll viewer / related artworks"),
                            ("Space  /  Double-click", "Toggle Fit / Zoom"),
                            ("Ctrl + Scroll", "Zoom at cursor"),
                            ("O", "Toggle Original quality"),
                            ("B", "Bookmark / Unbookmark"),
                            ("C", "Toggle Comments"),
                            ("Alt + ←  /  Mouse Back", "Previous artwork in history"),
                            ("Click tag (Shift / Alt)", "Search tag (AND / NOT / OR)"),
                            ("Esc / Click outside", "Close viewer"),
                        ],
                    );
                });
            });
        },
    );

    state.shortcuts_open = open;
}
