use std::sync::Arc;

use egui::{Align2, Color32, RichText, Rounding, Stroke, Vec2};
use fpixiv_core::models::SizeTier;

use crate::controller::Controller;
use crate::state::{AppEvent, UiState};
use crate::textures::TextureManager;
use crate::theme::{
    BG_BASE, BG_ELEVATED, BG_SURFACE, BORDER, BORDER_LIGHT, EMERALD_400, ROSE_500, SKY_400,
    SKY_500, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};

pub fn render_up_next_queue(
    ctx: &egui::Context,
    state: &mut UiState,
    ctrl: &Controller,
    textures: &mut TextureManager,
) {
    if state.viewer.queue.is_empty() {
        return;
    }

    egui::Area::new(egui::Id::new("up_next_queue_area"))
        .order(egui::Order::Foreground)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(18, 18, 18, 240))
                .stroke(Stroke::new(1.0, BORDER_LIGHT))
                .rounding(Rounding::same(12.0))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Up Next ({})", state.viewer.queue.len()))
                                .strong()
                                .size(12.0)
                                .color(TEXT_PRIMARY),
                        );
                        if ui.small_button("Clear").clicked() {
                            state.viewer.queue.clear();
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let mut open_idx = None;
                        for (idx, art) in state.viewer.queue.iter().take(4).enumerate() {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(48.0, 48.0), egui::Sense::click());
                            ui.painter().rect(
                                rect,
                                Rounding::same(6.0),
                                BG_SURFACE,
                                Stroke::new(1.0, BORDER),
                            );
                            if let Some(p0) = art.pages.first() {
                                let url = if !p0.square_medium.is_empty() {
                                    &p0.square_medium
                                } else {
                                    &p0.medium
                                };
                                if let Some((tex_id, _, _)) =
                                    textures.get_or_request(ctx, art.id, 0, SizeTier::SquareMedium, url)
                                {
                                    ui.painter().image(
                                        tex_id,
                                        rect.shrink(1.0),
                                        egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                }
                            }
                            if resp.on_hover_text(&art.title).clicked() {
                                open_idx = Some(idx);
                            }
                        }
                        if let Some(i) = open_idx {
                            let art = state.viewer.queue.remove(i);
                            ctrl.open_artwork(state, art, 0, true, None);
                        }
                    });
                });
        });
}

fn render_modal_scrim(ctx: &egui::Context, id: &str, open: &mut bool) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_exact_size(screen.size(), egui::Sense::click()).1;
            ui.painter().rect_filled(
                screen,
                Rounding::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, 195),
            );
            if resp.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                *open = false;
            }
        });
}

pub fn render_auth_modal(ctx: &egui::Context, state: &mut UiState, ctrl: &Controller) {
    if !state.auth_open {
        return;
    }

    let mut open = state.auth_open;
    render_modal_scrim(ctx, "auth_modal_scrim", &mut open);
    egui::Window::new("Pixiv Authentication")
        .open(&mut open)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(440.0, 0.0))
        .show(ctx, |ui| {
            ui.label(
                RichText::new(if state.auth_status.is_authenticated {
                    format!(
                        "Connected as {} (ID {})",
                        state.auth_status.user_name.as_deref().unwrap_or("Pixiv"),
                        state.auth_status.user_id.unwrap_or(0)
                    )
                } else if state.auth_status.has_refresh_token {
                    "OAuth refresh token saved in keyring.".to_owned()
                } else {
                    "Not signed in.".to_owned()
                })
                .size(12.0)
                .color(if state.auth_status.is_authenticated {
                    EMERALD_400
                } else {
                    TEXT_SECONDARY
                }),
            );

            if let Some(ref err) = state.auth_error {
                ui.add_space(6.0);
                ui.label(RichText::new(err).size(11.5).color(ROSE_500));
            }

            ui.add_space(10.0);
            ui.label(RichText::new("Browser PKCE Login").strong().size(12.5));
            if ui
                .add(
                    egui::Button::new(RichText::new("Open Pixiv Login in Browser").color(Color32::WHITE))
                        .fill(SKY_500)
                        .rounding(Rounding::same(6.0)),
                )
                .clicked()
            {
                ctrl.start_pkce_login();
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new("Paste redirect URL (pixiv://account/login?code=...) or raw code:")
                    .size(11.0)
                    .color(TEXT_SECONDARY),
            );
            ui.horizontal(|ui| {
                ui.add_sized(
                    [310.0, 26.0],
                    egui::TextEdit::singleline(&mut state.pkce_code_input),
                );
                if ui
                    .add_enabled(!state.auth_loading, egui::Button::new("Complete"))
                    .clicked()
                    && !state.pkce_code_input.trim().is_empty()
                {
                    let code = state.pkce_code_input.clone();
                    state.pkce_code_input.clear();
                    ctrl.complete_pkce_login(state, code);
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.label(RichText::new("Manual Token Entry").strong().size(12.5));
            ui.horizontal(|ui| {
                ui.label("Refresh Token:");
                ui.add(egui::TextEdit::singleline(&mut state.refresh_token_input).password(true));
            });
            ui.horizontal(|ui| {
                ui.label("PHPSESSID (opt):");
                ui.add(egui::TextEdit::singleline(&mut state.phpsessid_input).password(true));
            });
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!state.auth_loading, egui::Button::new("Save Credentials"))
                    .clicked()
                {
                    let rt = (!state.refresh_token_input.trim().is_empty())
                        .then(|| state.refresh_token_input.clone());
                    let php = (!state.phpsessid_input.trim().is_empty())
                        .then(|| state.phpsessid_input.clone());
                    state.refresh_token_input.clear();
                    state.phpsessid_input.clear();
                    ctrl.save_credentials(state, rt, php);
                }
                if ui
                    .add_enabled(!state.auth_loading, egui::Button::new("Clear Credentials"))
                    .clicked()
                {
                    ctrl.clear_credentials(state);
                }
            });
        });

    state.auth_open = open;
}

pub fn render_settings_modal(ctx: &egui::Context, state: &mut UiState, ctrl: &Controller) {
    if !state.settings_open {
        return;
    }

    let mut open = state.settings_open;
    render_modal_scrim(ctx, "settings_modal_scrim", &mut open);
    egui::Window::new("Settings")
        .open(&mut open)
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(430.0, 0.0))
        .show(ctx, |ui| {
            // Interface Zoom
            ui.horizontal(|ui| {
                ui.label(RichText::new("INTERFACE ZOOM").size(11.0).color(TEXT_SECONDARY));
                ui.label(RichText::new(format!("{}%", state.ui_zoom as i32)).monospace().color(SKY_400));
                if (state.ui_zoom - 100.0).abs() > 0.5 && ui.small_button("Reset").clicked() {
                    state.ui_zoom = 100.0;
                    ctrl.save_ui_zoom(100.0);
                }
            });
            if ui
                .add(egui::Slider::new(&mut state.ui_zoom, 75.0..=150.0).step_by(5.0))
                .changed()
            {
                ctrl.save_ui_zoom(state.ui_zoom);
            }

            ui.add_space(10.0);
            ui.label(RichText::new("BLACKLISTED TAGS").size(11.0).color(TEXT_SECONDARY));
            ui.horizontal(|ui| {
                let resp = ui.add_sized(
                    [310.0, 26.0],
                    egui::TextEdit::singleline(&mut state.bl_input)
                        .hint_text("e.g. gore, ai_generated, R-18G"),
                );
                if resp.changed() {
                    let word = state.bl_input.clone();
                    ctrl.trigger_autocomplete(state, &word, true);
                }
                if (ui.button("Add").clicked()
                    || (resp.has_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter))))
                    && !state.bl_input.trim().is_empty()
                {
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

            if state.bl_open && (!state.bl_suggestions.is_empty() || !state.bl_related.is_empty()) {
                egui::Frame::none()
                    .fill(BG_BASE)
                    .stroke(Stroke::new(1.0, BORDER))
                    .rounding(Rounding::same(6.0))
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        for tag in state.bl_suggestions.clone() {
                            if ui.selectable_label(false, format!("#{}", tag.name)).clicked() {
                                let t = tag.name.to_lowercase();
                                if !state.blacklisted_tags.contains(&t) {
                                    state.blacklisted_tags.push(t);
                                    ctrl.save_blacklist(state);
                                    state.recompute_filtered();
                                }
                                state.bl_input.clear();
                                state.bl_open = false;
                            }
                        }
                    });
            }

            ui.horizontal_wrapped(|ui| {
                let mut remove_tag = None;
                for tag in &state.blacklisted_tags {
                    if ui
                        .add(
                            egui::Button::new(format!("{tag}  ×"))
                                .fill(BG_BASE)
                                .stroke(Stroke::new(1.0, BORDER)),
                        )
                        .clicked()
                    {
                        remove_tag = Some(tag.clone());
                    }
                }
                if let Some(rm) = remove_tag {
                    state.blacklisted_tags.retain(|t| t != &rm);
                    ctrl.save_blacklist(state);
                    state.recompute_filtered();
                }
            });

            ui.add_space(10.0);
            ui.separator();
            if ui
                .button(if state.settings_nerd_open {
                    "Nerd Settings (Cache & Prefetch) ▾"
                } else {
                    "Nerd Settings (Cache & Prefetch) ▸"
                })
                .clicked()
            {
                state.settings_nerd_open = !state.settings_nerd_open;
            }

            if state.settings_nerd_open {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Prefetch Concurrency:");
                    ui.label(
                        RichText::new(format!("{} streams", state.prefetch_concurrency))
                            .monospace()
                            .color(SKY_400),
                    );
                });
                let mut conc = state.prefetch_concurrency as f32;
                if ui.add(egui::Slider::new(&mut conc, 2.0..=8.0).step_by(1.0)).changed() {
                    let c = conc as usize;
                    state.prefetch_concurrency = c;
                    ctrl.core.prefetcher.set_concurrency(c);
                    let _ = ctrl.core.presets.set_setting("prefetch_concurrency", &c.to_string());
                }

                ui.horizontal(|ui| {
                    ui.label("Disk Cache Limit (L2):");
                    for gib in [1u64, 2, 5] {
                        if ui
                            .selectable_label(state.l2_max_gib == gib, format!("{gib} GiB"))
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

                let l1_entries = ctrl.core.proxy.cache.l1.entry_count();
                let l1_mib = ctrl.core.proxy.cache.l1.weighted_size() as f64 / (1024.0 * 1024.0);
                let l2_mib = ctrl.core.proxy.cache.l2.total_bytes().unwrap_or(0) as f64 / (1024.0 * 1024.0);
                ui.label(
                    RichText::new(format!(
                        "L1: {l1_entries} items ({l1_mib:.2} MiB)  |  L2: {l2_mib:.2} MiB"
                    ))
                    .monospace()
                    .size(11.0)
                    .color(TEXT_SECONDARY),
                );

                if let Some(ref msg) = state.settings_status_msg {
                    ui.label(RichText::new(msg).size(11.5).color(EMERALD_400));
                }

                if ui.button("Clear L1 & Run L2 Eviction").clicked() {
                    ctrl.core.proxy.cache.l1.invalidate_all();
                    let core = Arc::clone(&ctrl.core);
                    let tx = ctrl.tx.clone();
                    ctrl.runtime.spawn(async move {
                        let res = core.proxy.cache.l2.evict_if_needed().await.map_err(|e| e.to_string());
                        let _ = tx.send(AppEvent::CacheEvicted(res));
                    });
                }
            }
        });

    state.settings_open = open;
    let _ = (BG_ELEVATED, TEXT_MUTED);
}
