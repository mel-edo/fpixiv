mod controller;
mod fonts;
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
use ui::modals::{render_auth_modal, render_settings_modal, render_up_next_queue};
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
        self.ctrl.process_events(&mut self.state, &mut self.rx);
        self.handle_global_shortcuts(ctx);

        // Auto-paginate filtered feeds if fewer than 24 items remain visible
        if !self.state.raw_artworks.is_empty()
            && self.state.filtered_artworks.len() < 24
            && self.state.next_offset.is_some()
            && !self.state.feed_loading
            && !self.state.feed_loading_more
            && self.state.feed_mode != FeedMode::History
            && self.state.auto_paginate_count < 4
        {
            self.state.auto_paginate_count += 1;
            self.ctrl.load_more_feed(&mut self.state);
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
                if let Some(ref err) = self.state.feed_error {
                    egui::Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(239, 68, 68, 25))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(239, 68, 68, 90)))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(err).size(12.0).color(theme::ROSE_500));
                        });
                }

                // Pending Home Refresh Banner
                if self.state.feed_mode == FeedMode::Recommended
                    && self.state.pending_home_feed.is_some()
                {
                    egui::Area::new(egui::Id::new("pending_home_pill"))
                        .order(egui::Order::Foreground)
                        .anchor(Align2::CENTER_TOP, Vec2::new(0.0, 118.0))
                        .show(ctx, |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("↻  New artworks available, click to refresh")
                                            .size(12.0)
                                            .color(theme::TEXT_PRIMARY),
                                    )
                                    .fill(theme::BG_SURFACE)
                                    .stroke(Stroke::new(1.0, theme::SKY_500))
                                    .rounding(Rounding::same(8.0)),
                                )
                                .clicked()
                            {
                                self.ctrl.apply_pending_home_feed(&mut self.state);
                            }
                        });
                }

                if self.state.feed_force_refreshing
                    || (self.state.feed_loading && self.state.filtered_artworks.is_empty())
                {
                    let elapsed = self.state.boot_started.elapsed().as_secs_f32();
                    let expanded = (elapsed % 2.0) > 0.34;
                    let pct = (((elapsed * 0.65) % 0.85) + 0.12).min(0.95);
                    ui.centered_and_justified(|ui| {
                        render_fpx_brand_loader(ui, expanded, pct, 1.0);
                    });
                    ctx.request_repaint();
                } else if self.state.filtered_artworks.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(ui.available_height() * 0.35);
                            let msg = if self.state.feed_mode == FeedMode::History {
                                "No view history yet."
                            } else if self.state.auth_status.has_refresh_token {
                                "No artworks match your current feed or filter."
                            } else {
                                "Connect your Pixiv OAuth refresh token to start browsing."
                            };
                            ui.label(RichText::new(msg).size(14.0).color(theme::TEXT_SECONDARY));
                            if !self.state.auth_status.has_refresh_token {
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
                        self.state.ui_zoom,
                        250.0,
                        self.state.feed_loading_more,
                        self.state.crossfade_alpha,
                        &mut self.textures,
                        &self.ctrl,
                        &mut self.main_grid,
                    ) {
                        handle_grid_action(act, &mut self.state, &self.ctrl);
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

        // Query Syntax Error Toast
        if let Some((ref err, started)) = self.state.query_error.clone() {
            if started.elapsed().as_secs_f32() < 3.5 {
                egui::Area::new(egui::Id::new("query_syntax_toast"))
                    .order(egui::Order::Foreground)
                    .anchor(Align2::CENTER_BOTTOM, Vec2::new(0.0, -20.0))
                    .show(ctx, |ui| {
                        egui::Frame::none()
                            .fill(Color32::from_rgb(69, 10, 10))
                            .stroke(Stroke::new(1.0, theme::ROSE_500))
                            .rounding(Rounding::same(10.0))
                            .inner_margin(egui::Margin::symmetric(14.0, 8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(err).size(12.0).color(Color32::WHITE));
                                    if ui.small_button("×").clicked() {
                                        self.state.query_error = None;
                                    }
                                });
                            });
                    });
            } else {
                self.state.query_error = None;
            }
        }

        // Modals
        render_auth_modal(ctx, &mut self.state, &self.ctrl);
        render_settings_modal(ctx, &mut self.state, &self.ctrl);

        // Startup Splash: Welcome / Welcome back -> f(px) -> f(ast) pixiv + fade-out
        if !self.state.splash_dismissed {
            let elapsed = self.state.boot_started.elapsed().as_secs_f32();
            let ready = !self.state.auth_status.has_refresh_token
                || self.state.initial_images_ready
                || elapsed > 3.8;
            let anim_done = elapsed >= 1.45;
            let done_at = if anim_done && ready { 1.45f32 } else { 3.8f32 };

            let fade_out_start = if anim_done && ready {
                elapsed.max(1.45).min(done_at + 0.12)
            } else {
                3.8
            };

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
            let _ = fade_out_start;

            if !self.state.splash_dismissed {
                let screen = ctx.screen_rect();
                egui::Area::new(egui::Id::new("startup_splash"))
                    .order(egui::Order::Tooltip)
                    .fixed_pos(screen.min)
                    .show(ctx, |ui| {
                        ui.set_min_size(screen.size());
                        ui.multiply_opacity(alpha);
                        ui.painter().rect_filled(screen, Rounding::ZERO, theme::BG_BASE);

                        let is_logged_in = self.state.auth_status.has_refresh_token
                            || self.state.auth_status.is_authenticated;
                        let center = screen.center();

                        if elapsed < 0.58 {
                            let welcome_alpha = (elapsed / 0.22).clamp(0.0, 1.0);
                            ui.painter().text(
                                center,
                                Align2::CENTER_CENTER,
                                if is_logged_in { "Welcome back" } else { "Welcome" },
                                egui::FontId::proportional(22.0),
                                Color32::from_rgba_unmultiplied(
                                    229,
                                    229,
                                    229,
                                    (welcome_alpha * 255.0) as u8,
                                ),
                            );
                        } else {
                            let expanded = elapsed >= 0.92;
                            let pct = if ready && anim_done {
                                1.0
                            } else {
                                (0.12 + (elapsed - 0.58) * 0.55).clamp(0.12, 0.94)
                            };
                            let box_rect = egui::Rect::from_center_size(center, Vec2::new(260.0, 90.0));
                            ui.allocate_ui_at_rect(box_rect, |ui| {
                                render_fpx_brand_loader(ui, expanded, pct, alpha);
                            });
                        }
                    });
                ctx.request_repaint();
            }
        }
    }
}

fn render_fpx_brand_loader(ui: &mut egui::Ui, expanded: bool, progress: f32, alpha: f32) {
    let a = (alpha * 255.0).round() as u8;
    let white = Color32::from_rgba_unmultiplied(255, 255, 255, a);
    let sky = Color32::from_rgba_unmultiplied(56, 189, 248, a);
    let track = Color32::from_rgba_unmultiplied(38, 38, 38, a);

    ui.vertical_centered(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let total_w = if expanded { 154.0 } else { 72.0 };
            let pad = ((ui.available_width() - total_w) * 0.5).max(0.0);
            ui.add_space(pad);
            ui.label(RichText::new("f").strong().size(30.0).color(white));
            ui.label(RichText::new("(").strong().size(30.0).color(sky));
            ui.label(
                RichText::new(if expanded { "ast" } else { "px" })
                    .strong()
                    .size(30.0)
                    .color(sky),
            );
            ui.label(RichText::new(")").strong().size(30.0).color(sky));
            if expanded {
                ui.add_space(6.0);
                ui.label(RichText::new("pixiv").strong().size(30.0).color(white));
            }
        });
        ui.add_space(10.0);
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(176.0, 3.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, Rounding::same(1.5), track);
        let fill_w = bar_rect.width() * progress.clamp(0.0, 1.0);
        let fill_rect = egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
        ui.painter()
            .rect_filled(fill_rect, Rounding::same(1.5), sky);
    });
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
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
