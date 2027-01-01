mod controller;
mod fonts;
mod single_instance;
mod state;
mod svg;
mod textures;
mod theme;
mod ui;

use std::sync::Arc;
use std::time::Instant;

use egui::{Align2, Color32, RichText, Rounding, Stroke, TextureHandle, TextureOptions, Vec2};
use fpixiv_core::CoreContext;
use tokio::sync::mpsc;

use controller::Controller;
use state::{AppEvent, FeedMode, UiState};
use textures::TextureManager;
use ui::grid::{handle_grid_action, render_masonry_grid, GridRuntime};
use ui::header::render_header;
use ui::modals::{
    render_auth_modal, render_settings_modal, render_shortcuts_modal, render_up_next_queue,
};
use ui::tag_builder::render_tag_builder;
use ui::viewer::render_viewer;

const WORDMARK_SVG: &[u8] = include_bytes!("../../../assets/wordmark-dark.svg");
const ICON_SVG: &[u8] = include_bytes!("../../../assets/icon.svg");

struct FpixivApp {
    state: UiState,
    ctrl: Controller,
    rx: mpsc::UnboundedReceiver<AppEvent>,
    textures: TextureManager,
    main_grid: GridRuntime,
    related_grid: GridRuntime,
    wordmark: Option<TextureHandle>,
    native_ppp: Option<f32>,
    _runtime: tokio::runtime::Runtime,
}

impl FpixivApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply_dark_theme(&cc.egui_ctx);
        fonts::configure_fonts(&cc.egui_ctx);

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to create tokio runtime");

        let core = runtime
            .block_on(CoreContext::init())
            .expect("failed to initialize fpixiv-core");
        let core = Arc::new(core);

        let (tx, rx) = mpsc::unbounded_channel();
        single_instance::start_instance_listener(
            Arc::clone(&core),
            runtime.handle().clone(),
            tx.clone(),
            cc.egui_ctx.clone(),
        );
        let ctrl = Controller::new(Arc::clone(&core), runtime.handle().clone(), tx);
        let textures = TextureManager::new(Arc::clone(&core.proxy), runtime.handle().clone());

        let mut state = UiState::default();
        ctrl.load_persisted_state(&mut state);

        let wordmark = svg::rasterize_svg(WORDMARK_SVG, 52).map(|img| {
            cc.egui_ctx
                .load_texture("wordmark", img, TextureOptions::LINEAR)
        });

        Self {
            state,
            ctrl,
            rx,
            textures,
            main_grid: GridRuntime::default(),
            related_grid: GridRuntime::default(),
            wordmark,
            native_ppp: None,
            _runtime: runtime,
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &egui::Context) {
        let mut focus_search = false;
        let mut reload_home = false;
        let mut zoom_delta = 0.0f32;
        let mut zoom_reset = false;

        ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            if (ctrl && i.key_pressed(egui::Key::K))
                || (!self.state.query_focused
                    && !self.state.auth_open
                    && !self.state.settings_open
                    && !self.state.shortcuts_open
                    && self.state.viewer.active_artwork.is_none()
                    && i.key_pressed(egui::Key::Slash))
            {
                focus_search = true;
            }
            if ctrl && !i.modifiers.shift && i.key_pressed(egui::Key::R) {
                reload_home = true;
            }
            if ctrl && (i.key_pressed(egui::Key::Equals) || i.key_pressed(egui::Key::Plus)) {
                zoom_delta += 10.0;
            }
            if ctrl && i.key_pressed(egui::Key::Minus) {
                zoom_delta -= 10.0;
            }
            if ctrl && i.key_pressed(egui::Key::Num0) {
                zoom_reset = true;
            }
        });

        if focus_search {
            self.state.query_focus_requested = true;
            self.state.query_select_all_requested = true;
        }
        if reload_home && !self.state.feed_loading {
            if !self.state.query_text.trim().is_empty() || self.state.feed_mode == FeedMode::Search {
                self.state.query_text.clear();
                self.state.query_error = None;
                self.ctrl
                    .load_feed(&mut self.state, Some(FeedMode::Recommended), true, false);
            } else if self.state.feed_mode != FeedMode::History {
                self.ctrl.load_feed(&mut self.state, None, true, false);
            }
        }
        if zoom_reset {
            self.state.ui_zoom = 100.0;
            self.ctrl.save_ui_zoom(100.0);
        } else if zoom_delta.abs() > 0.1 {
            self.state.ui_zoom = (self.state.ui_zoom + zoom_delta).clamp(75.0, 150.0);
            self.ctrl.save_ui_zoom(self.state.ui_zoom);
        }
    }
}

impl eframe::App for FpixivApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let base_ppp = *self.native_ppp.get_or_insert_with(|| ctx.pixels_per_point());
        let desired_ppp = base_ppp * 1.15 * (self.state.ui_zoom / 100.0);
        if (ctx.pixels_per_point() - desired_ppp).abs() > 0.01 {
            ctx.set_pixels_per_point(desired_ppp);
        }

        self.textures.begin_frame(ctx);
        self.ctrl.process_events(ctx, &mut self.state, &mut self.rx);
        self.handle_global_shortcuts(ctx);

        // Boost vertical scroll speed and support ArrowUp/ArrowDown scrolling in both feed and viewer.
        // When the viewer is zooming (Ctrl+Scroll or scale > 1.0), consume scroll delta for zoom
        // so the outer ScrollArea never scrolls underneath.
        let allow_arrow_scroll = !self.state.query_focused
            && !self.state.auth_open
            && !self.state.settings_open
            && !self.state.ac_open;
        let mut zoom_scroll_y = 0.0f32;
        let viewer_active = self.state.viewer.active_artwork.is_some();
        let viewer_zoomed = self.state.viewer.scale > 1.0;
        ctx.input_mut(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            if viewer_active && (ctrl || viewer_zoomed) {
                zoom_scroll_y = if i.raw_scroll_delta.y.abs() > 0.01 {
                    i.raw_scroll_delta.y
                } else {
                    i.smooth_scroll_delta.y
                };
                i.raw_scroll_delta = Vec2::ZERO;
                i.smooth_scroll_delta = Vec2::ZERO;
            } else {
                i.smooth_scroll_delta.y *= 2.8;
                if allow_arrow_scroll {
                    if i.key_down(egui::Key::ArrowDown) {
                        i.smooth_scroll_delta.y -= 32.0;
                    }
                    if i.key_down(egui::Key::ArrowUp) {
                        i.smooth_scroll_delta.y += 32.0;
                    }
                }
            }
        });
        self.state.viewer.zoom_scroll_delta_y = zoom_scroll_y;

        // Auto-paginate filtered feeds until enough artworks are visible to scroll,
        // but stop quickly (3 pages) if 0 results match so empty searches don't spin.
        let target_visible = 36usize;
        let max_auto_pages = if self.state.filtered_artworks.is_empty() { 3 } else { 12 };
        if !self.state.raw_artworks.is_empty()
            && self.state.filtered_artworks.len() < target_visible
            && self.state.next_offset.is_some()
            && !self.state.feed_loading
            && !self.state.feed_loading_more
            && self.state.feed_mode != FeedMode::History
            && self.state.auto_paginate_count < max_auto_pages
        {
            self.state.auto_paginate_count += 1;
            self.ctrl.load_more_feed(&mut self.state);
        }

        if self.state.feed_loading
            || self.state.feed_loading_more
            || self.state.auth_loading
            || self.state.viewer.ugoira_loading
            || self.state.viewer.related.as_ref().is_some_and(|r| r.loading)
            || self.state.viewer.comments.as_ref().is_some_and(|c| c.loading)
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        // Crossfade alpha animation on feed swaps
        if let Some(started) = self.state.crossfade_start {
            let t = (started.elapsed().as_secs_f32() / 0.25).clamp(0.0, 1.0);
            self.state.crossfade_alpha = t;
            if t >= 1.0 {
                self.state.crossfade_start = None;
            } else {
                ctx.request_repaint();
            }
        }

        // Top Header + Search Bar
        egui::TopBottomPanel::top("top_header")
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_BASE)
                    .stroke(Stroke::new(1.0, theme::BORDER))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                let wm = self
                    .wordmark
                    .as_ref()
                    .map(|t| (t.id(), t.size_vec2()));
                render_header(ui, &mut self.state, &self.ctrl, wm);
                ui.add_space(6.0);
                render_tag_builder(ui, ctx, &mut self.state, &self.ctrl);
            });

        // Main Feed Panel
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme::BG_BASE))
            .show(ctx, |ui| {
                // Pending Home Refresh Banner (auto-dismisses after 3s or fades out on other UI interaction)
                if self.state.pending_home_shown_at.is_some()
                    && self.state.pending_home_fade_out_at.is_none()
                {
                    let timed_out = self
                        .state
                        .pending_home_shown_at
                        .is_some_and(|t| t.elapsed().as_secs_f32() >= 3.0);
                    let interacted_elsewhere = self.state.feed_mode != FeedMode::Recommended
                        || self.state.auth_open
                        || self.state.settings_open
                        || self.state.query_focused
                        || self.state.viewer.active_artwork.is_some();
                    if timed_out || interacted_elsewhere {
                        self.state.pending_home_fade_out_at = Some(Instant::now());
                    }
                }

                if let Some(shown_at) = self.state.pending_home_shown_at {
                    if self.state.pending_home_feed.is_some() {
                        let fade_in = (shown_at.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                        let fade_out = match self.state.pending_home_fade_out_at {
                            Some(fo) => {
                                let t = (fo.elapsed().as_secs_f32() / 0.22).clamp(0.0, 1.0);
                                if t >= 1.0 {
                                    self.state.pending_home_shown_at = None;
                                    self.state.pending_home_fade_out_at = None;
                                    0.0
                                } else {
                                    1.0 - t
                                }
                            }
                            None => 1.0,
                        };
                        let p_alpha = fade_in.min(fade_out);
                        if p_alpha > 0.01 {
                            if p_alpha < 1.0 || self.state.pending_home_fade_out_at.is_none() {
                                ctx.request_repaint();
                            }
                            egui::Area::new(egui::Id::new("pending_home_pill"))
                                .order(egui::Order::Foreground)
                                .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 106.0))
                                .show(ctx, |ui| {
                                    ui.multiply_opacity(p_alpha);
                                    let resp = egui::Frame::none()
                                        .fill(Color32::from_rgba_unmultiplied(23, 23, 23, 242))
                                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                                        .rounding(Rounding::same(10.0))
                                        .inner_margin(egui::Margin::symmetric(14.0, 7.0))
                                        .shadow(egui::Shadow {
                                            offset: Vec2::new(0.0, 6.0),
                                            blur: 16.0,
                                            spread: 0.0,
                                            color: Color32::from_rgba_unmultiplied(0, 0, 0, 140),
                                        })
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (ic_rect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(16.0),
                                                    egui::Sense::hover(),
                                                );
                                                ui::icons::paint_reload(
                                                    ui.painter(),
                                                    ic_rect.center(),
                                                    5.5,
                                                    theme::SKY_400,
                                                );
                                                ui.label(
                                                    RichText::new(
                                                        "New artworks available, click to refresh",
                                                    )
                                                    .size(12.0)
                                                    .color(theme::TEXT_PRIMARY),
                                                );
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click());
                                    if resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if resp.clicked() {
                                        self.ctrl.apply_pending_home_feed(&mut self.state);
                                    }
                                });
                        }
                    } else {
                        self.state.pending_home_shown_at = None;
                        self.state.pending_home_fade_out_at = None;
                    }
                }

                let mut predecode_ratio = 0.0f32;
                if let Some(deadline) = self.state.feed_predecoding_until {
                    let check_n = self.state.filtered_artworks.len().min(12).max(1);
                    let mut ready_n = 0usize;
                    for art in self.state.filtered_artworks.iter().take(check_n) {
                        if let Some(p0) = art.pages.first() {
                            let url = if !p0.medium.is_empty() {
                                &p0.medium
                            } else {
                                &p0.square_medium
                            };
                            if self
                                .textures
                                .get_or_request(
                                    ctx,
                                    art.id,
                                    0,
                                    fpixiv_core::models::SizeTier::Medium,
                                    url,
                                )
                                .is_some()
                            {
                                ready_n += 1;
                            }
                        } else {
                            ready_n += 1;
                        }
                    }
                    predecode_ratio = ready_n as f32 / check_n as f32;
                    if ready_n >= check_n || Instant::now() >= deadline {
                        self.state.feed_predecoding_until = None;
                        self.state.feed_loader_progress = 1.0;
                        self.state.crossfade_alpha = 0.0;
                        self.state.crossfade_start = Some(Instant::now());
                    }
                }

                if self.state.feed_force_refreshing
                    || self.state.feed_loading
                    || self.state.feed_predecoding_until.is_some()
                    || (self.state.filtered_artworks.is_empty() && self.state.feed_loading_more)
                {
                    let elapsed = self
                        .state
                        .feed_load_started
                        .map(|t| t.elapsed().as_secs_f32())
                        .unwrap_or(0.0);
                    let expand_t = ((elapsed - 0.34) / 0.45).clamp(0.0, 1.0);
                    let target_pct = if self.state.feed_predecoding_until.is_some() {
                        0.68 + 0.32 * predecode_ratio
                    } else {
                        0.10 + 0.58 * (1.0 - (-elapsed * 0.9).exp())
                    };
                    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);
                    self.state.feed_loader_progress +=
                        (target_pct - self.state.feed_loader_progress) * (1.0 - (-dt * 10.0).exp());
                    let pct = self.state.feed_loader_progress.clamp(0.10, 1.0);
                    ui.centered_and_justified(|ui| {
                        let center = ui.max_rect().center();
                        render_fpx_brand_loader(ui, center, expand_t, pct, 1.0);
                    });
                    ctx.request_repaint();
                } else if self.state.filtered_artworks.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(ui.available_height() * 0.35);
                            let is_authed = self.state.auth_status.has_refresh_token
                                || self.state.auth_status.is_authenticated;
                            let msg = if !is_authed {
                                "Connect your Pixiv OAuth refresh token to start browsing."
                                    .to_owned()
                            } else if self.state.feed_mode == FeedMode::History {
                                "No view history yet.".to_owned()
                            } else if !self.state.raw_artworks.is_empty()
                                && self.state.next_offset.is_none()
                            {
                                format!(
                                    "All {} results from Pixiv were hidden by active filters.",
                                    self.state.raw_artworks.len()
                                )
                            } else {
                                "No artworks match your current feed or filter.".to_owned()
                            };
                            ui.label(RichText::new(msg).size(14.0).color(theme::TEXT_SECONDARY));
                            if is_authed
                                && self.state.feed_mode != FeedMode::History
                                && !self.state.raw_artworks.is_empty()
                                && self.state.active_filter_count() > 0
                            {
                                ui.add_space(10.0);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Reset Filters")
                                                .size(12.5)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme::SKY_500)
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .clicked()
                                {
                                    self.state.local_filters = Default::default();
                                    self.ctrl.save_local_filters(&self.state);
                                    self.state.recompute_filtered();
                                }
                            }
                            if !is_authed {
                                ui.add_space(10.0);
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("Configure Pixiv Auth")
                                                .size(12.5)
                                                .color(Color32::WHITE),
                                        )
                                        .fill(theme::SKY_500)
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .clicked()
                                {
                                    self.state.auth_open = true;
                                }
                            }
                        });
                    });
                } else {
                    let artworks = self.state.filtered_artworks.clone();
                    if let Some(act) = render_masonry_grid(
                        ui,
                        ctx,
                        &artworks,
                        self.state.feed_scroll_seq,
                        self.state.ui_zoom,
                        250.0,
                        self.state.feed_loading_more && self.state.next_offset.is_some(),
                        self.state.feed_mode == FeedMode::History,
                        self.state.crossfade_alpha,
                        &mut self.textures,
                        &self.ctrl,
                        &mut self.main_grid,
                    ) {
                        handle_grid_action(act, ctx, &mut self.state, &self.ctrl);
                    }
                    if self.state.next_offset.is_none()
                        && !self.state.feed_loading
                        && !self.state.feed_loading_more
                        && self.state.feed_mode != FeedMode::History
                        && self.state.raw_artworks.len() > self.state.filtered_artworks.len()
                    {
                        let hidden =
                            self.state.raw_artworks.len() - self.state.filtered_artworks.len();
                        ui.add_space(12.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "End of results · showing {} of {} ({} hidden by active filters)",
                                    self.state.filtered_artworks.len(),
                                    self.state.raw_artworks.len(),
                                    hidden
                                ))
                                .size(12.0)
                                .color(theme::TEXT_MUTED),
                            );
                        });
                        ui.add_space(16.0);
                    }
                }
            });

        // Fullscreen Viewer Overlay
        render_viewer(
            ctx,
            &mut self.state,
            &self.ctrl,
            &mut self.textures,
            &mut self.related_grid,
        );

        // Sticky Up Next Queue
        render_up_next_queue(ctx, &mut self.state, &self.ctrl, &mut self.textures);

        // Query / Auth Error Toast with smooth fade-in and fade-out
        if let Some((ref err, started)) = self.state.query_error.clone() {
            let elapsed = started.elapsed().as_secs_f32();
            let duration = 3.5f32;
            if elapsed < duration {
                let fade_in = (elapsed / 0.18).clamp(0.0, 1.0);
                let fade_out = ((duration - elapsed) / 0.25).clamp(0.0, 1.0);
                let t_alpha = fade_in.min(fade_out);
                if t_alpha < 1.0 {
                    ctx.request_repaint();
                }
                egui::Area::new(egui::Id::new("query_syntax_toast"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -20.0))
                    .show(ctx, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.multiply_opacity(t_alpha);
                        egui::Frame::none()
                            .fill(Color32::from_rgb(69, 10, 10))
                            .stroke(Stroke::new(1.0, theme::ROSE_500))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(err).size(12.0).color(Color32::WHITE));
                                    let (x_rect, x_resp) =
                                        ui.allocate_exact_size(Vec2::splat(20.0), egui::Sense::click());
                                    ui.painter().circle_filled(
                                        x_rect.center(),
                                        10.0,
                                        if x_resp.hovered() {
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 45)
                                        } else {
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 20)
                                        },
                                    );
                                    ui::icons::paint_close_x(
                                        ui.painter(),
                                        x_rect.center(),
                                        3.5,
                                        Color32::WHITE,
                                    );
                                    if x_resp.hovered() {
                                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if x_resp.clicked() {
                                        self.state.query_error = None;
                                    }
                                });
                            });
                    });
            } else {
                self.state.query_error = None;
            }
        }

        // Subtle Info / Shortcut Feedback Toast
        if let Some((ref msg, started)) = self.state.info_toast.clone() {
            let elapsed = started.elapsed().as_secs_f32();
            let duration = 2.2f32;
            if elapsed < duration {
                let fade_in = (elapsed / 0.14).clamp(0.0, 1.0);
                let fade_out = ((duration - elapsed) / 0.25).clamp(0.0, 1.0);
                let t_alpha = fade_in.min(fade_out);
                if t_alpha < 1.0 {
                    ctx.request_repaint();
                }
                let y_off = if self.state.query_error.is_some() { -62.0 } else { -20.0 };
                egui::Area::new(egui::Id::new("info_feedback_toast"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, y_off))
                    .show(ctx, |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        ui.multiply_opacity(t_alpha);
                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(24, 24, 27, 238))
                            .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 7.0))
                            .show(ui, |ui| {
                                ui.label(RichText::new(msg).size(12.0).color(Color32::WHITE));
                            });
                    });
            } else {
                self.state.info_toast = None;
            }
        }

        // Modals
        render_auth_modal(ctx, &mut self.state, &self.ctrl);
        render_settings_modal(ctx, &mut self.state, &self.ctrl);
        render_shortcuts_modal(ctx, &mut self.state);

        // Startup Splash: smooth Welcome / Welcome back -> f(px) -> f(ast) pixiv + fade-out
        if !self.state.splash_dismissed {
            let elapsed = self.state.boot_started.elapsed().as_secs_f32();
            let ready = !self.state.auth_status.has_refresh_token
                || self.state.initial_images_ready
                || elapsed > 3.8;
            let anim_done = elapsed >= 1.45;

            let alpha = if ready && anim_done {
                let since_ready = (elapsed - 1.45).max(0.0);
                if since_ready > 0.34 {
                    self.state.splash_dismissed = true;
                    0.0
                } else if since_ready > 0.12 {
                    1.0 - ((since_ready - 0.12) / 0.22).clamp(0.0, 1.0)
                } else {
                    1.0
                }
            } else {
                1.0
            };

            if !self.state.splash_dismissed {
                let screen = ctx.screen_rect();
                egui::Area::new(egui::Id::new("startup_splash"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(screen.min)
                    .show(ctx, |ui| {
                        ui.set_min_size(screen.size());
                        ui.painter().rect_filled(
                            screen,
                            Rounding::ZERO,
                            Color32::from_rgba_unmultiplied(10, 10, 10, (alpha * 255.0) as u8),
                        );

                        let is_logged_in = self.state.auth_status.has_refresh_token
                            || self.state.auth_status.is_authenticated;
                        let center = screen.center();

                        // Stage 1: Welcome / Welcome back (0.0s .. 0.64s) — completes before f(px) appears
                        if elapsed < 0.65 {
                            let in_t = (elapsed / 0.20).clamp(0.0, 1.0);
                            let fade_in = 1.0 - (1.0 - in_t).powi(3);
                            let out_t = ((elapsed - 0.42) / 0.22).clamp(0.0, 1.0);
                            let fade_out = 1.0 - (out_t * out_t * (3.0 - 2.0 * out_t));
                            let w_alpha = (fade_in * fade_out * alpha).clamp(0.0, 1.0);
                            let slide_y = if elapsed > 0.42 {
                                -8.0 * out_t
                            } else {
                                (1.0 - fade_in) * 8.0
                            };
                            let welcome_text =
                                if is_logged_in { "Welcome back" } else { "Welcome" };
                            let welcome_pos = center + Vec2::new(0.0, slide_y);
                            let welcome_font = egui::FontId::proportional(25.0);
                            // Crisp semibold weight pass over egui's default proportional font
                            ui.painter().text(
                                welcome_pos + Vec2::new(0.65, 0.0),
                                Align2::CENTER_CENTER,
                                welcome_text,
                                welcome_font.clone(),
                                Color32::from_rgba_unmultiplied(
                                    248,
                                    248,
                                    248,
                                    (w_alpha * 0.55 * 255.0) as u8,
                                ),
                            );
                            ui.painter().text(
                                welcome_pos,
                                Align2::CENTER_CENTER,
                                welcome_text,
                                welcome_font,
                                Color32::from_rgba_unmultiplied(
                                    248,
                                    248,
                                    248,
                                    (w_alpha * 255.0) as u8,
                                ),
                            );
                        }

                        // Stage 2 -> 3: f(px) appears cleanly after Welcome fades out, then morphs into f(ast) pixiv
                        if elapsed >= 0.68 {
                            let in_t = ((elapsed - 0.68) / 0.26).clamp(0.0, 1.0);
                            let brand_in = 1.0 - (1.0 - in_t).powi(3);
                            let brand_slide = (1.0 - brand_in) * 8.0;
                            let expand_t = ((elapsed - 1.00) / 0.45).clamp(0.0, 1.0);
                            let pct = if ready && anim_done {
                                1.0
                            } else {
                                (0.12 + (elapsed - 0.56) * 0.55).clamp(0.12, 0.95)
                            };
                            render_fpx_brand_loader(
                                ui,
                                center + Vec2::new(0.0, brand_slide),
                                expand_t,
                                pct,
                                brand_in * alpha,
                            );
                        }
                    });
                ctx.request_repaint();
            }
        }
    }
}

fn render_fpx_brand_loader(
    ui: &mut egui::Ui,
    center: egui::Pos2,
    expand_t: f32,
    progress: f32,
    alpha: f32,
) {
    // Cubic ease-out for smooth morphing
    let ease = 1.0 - (1.0 - expand_t.clamp(0.0, 1.0)).powi(3);
    let a = (alpha * 255.0).round() as u8;
    let white = Color32::from_rgba_unmultiplied(255, 255, 255, a);
    let sky = Color32::from_rgba_unmultiplied(56, 189, 248, a);
    let track = Color32::from_rgba_unmultiplied(38, 38, 38, a);

    let painter = ui.painter();
    let font = egui::FontId::proportional(30.0);

    let g_f = painter.layout_no_wrap("f".to_owned(), font.clone(), white);
    let g_lp = painter.layout_no_wrap("(".to_owned(), font.clone(), sky);
    let g_p = painter.layout_no_wrap("p".to_owned(), font.clone(), sky);
    let g_x = painter.layout_no_wrap("x".to_owned(), font.clone(), sky);
    let g_ast = painter.layout_no_wrap("ast".to_owned(), font.clone(), sky);
    let g_rp = painter.layout_no_wrap(")".to_owned(), font.clone(), sky);
    let g_pixiv = painter.layout_no_wrap("pixiv".to_owned(), font.clone(), white);

    let px_w = g_p.size().x + g_x.size().x;
    let ast_w = g_ast.size().x;
    let mid_w = px_w + (ast_w - px_w) * ease;
    let pixiv_gap = 7.0 * ease;
    let pixiv_w = g_pixiv.size().x * ease;
    let total_w = g_f.size().x + g_lp.size().x + mid_w + g_rp.size().x + pixiv_gap + pixiv_w;

    // Smoothly interpolate each glyph's X from centered `f(px)` to final `f(ast) pixiv`
    let mut x = center.x - total_w * 0.5;
    let text_y = center.y - 26.0;

    painter.galley(egui::Pos2::new(x, text_y), g_f.clone(), white);
    x += g_f.size().x;
    painter.galley(egui::Pos2::new(x, text_y), g_lp.clone(), sky);
    x += g_lp.size().x;

    // `p` and `x` smoothly slide slightly outward and fade out as `ast` fades in centered
    let px_alpha = ((1.0 - ease * 1.45).clamp(0.0, 1.0) * alpha * 255.0) as u8;
    if px_alpha > 0 {
        let col = Color32::from_rgba_unmultiplied(56, 189, 248, px_alpha);
        let p_x = x + (mid_w * 0.5 - px_w * 0.5) * ease * 0.4;
        painter.galley(
            egui::Pos2::new(p_x, text_y),
            painter.layout_no_wrap("p".to_owned(), font.clone(), col),
            col,
        );
        painter.galley(
            egui::Pos2::new(p_x + g_p.size().x + ease * 4.0, text_y),
            painter.layout_no_wrap("x".to_owned(), font.clone(), col),
            col,
        );
    }

    let ast_alpha = ((ease * 1.25 - 0.15).clamp(0.0, 1.0) * alpha * 255.0) as u8;
    if ast_alpha > 0 {
        let col = Color32::from_rgba_unmultiplied(56, 189, 248, ast_alpha);
        let ast_x = x + (mid_w - ast_w) * 0.5;
        painter.galley(
            egui::Pos2::new(ast_x, text_y),
            painter.layout_no_wrap("ast".to_owned(), font.clone(), col),
            col,
        );
    }
    x += mid_w;

    painter.galley(egui::Pos2::new(x, text_y), g_rp.clone(), sky);
    x += g_rp.size().x + pixiv_gap;

    let pixiv_a = (ease * alpha * 255.0) as u8;
    if pixiv_a > 0 {
        let col = Color32::from_rgba_unmultiplied(255, 255, 255, pixiv_a);
        let slide_in = (1.0 - ease) * 6.0;
        painter.galley(
            egui::Pos2::new(x - slide_in, text_y),
            painter.layout_no_wrap("pixiv".to_owned(), font, col),
            col,
        );
    }

    // Progress bar below
    let bar_rect = egui::Rect::from_center_size(center + Vec2::new(0.0, 22.0), Vec2::new(176.0, 3.0));
    painter.rect_filled(bar_rect, Rounding::same(1.5), track);
    let fill_w = bar_rect.width() * progress.clamp(0.0, 1.0);
    let fill_rect = egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
    painter.rect_filled(fill_rect, Rounding::same(1.5), sky);
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if single_instance::forward_to_existing_instance(&args) {
        return Ok(());
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new("warn,wgpu_hal::vulkan::conv=error")
            }),
        )
        .init();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("fpixiv")
        .with_inner_size([1280.0, 840.0])
        .with_min_inner_size([800.0, 600.0]);
    if let Some(icon) = svg::load_window_icon(ICON_SVG) {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        vsync: true,
        ..Default::default()
    };

    let _ = Instant::now();
    eframe::run_native(
        "fpixiv",
        options,
        Box::new(|cc| Ok(Box::new(FpixivApp::new(cc)))),
    )
}
