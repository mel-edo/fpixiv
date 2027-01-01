use std::collections::HashMap;
use std::time::Instant;

use egui::{Color32, FontId, Pos2, Rect, Rounding, Sense, Stroke, Vec2};
use fpixiv_core::models::{Artwork, CacheKey, SizeTier};

use crate::controller::Controller;
use crate::state::{FeedMode, UiState};
use crate::textures::TextureManager;
use crate::theme::{AMBER_500, BG_SURFACE, BORDER, ROSE_500, ROSE_600};
use crate::ui::icons::{paint_close_x, paint_heart, paint_vertical_gradient};

const GAP: f32 = 12.0;
const PADDING: f32 = 16.0;

pub struct GridRuntime {
    pub hover_id: Option<u64>,
    pub hover_started: Option<Instant>,
    pub hover_prefetch_sent: bool,
    pub last_scroll_offset: f32,
    pub scrolling_until: Option<Instant>,
    pub last_load_more: Option<Instant>,
    pub heart_pops: HashMap<u64, Instant>,
    pub hover_alphas: HashMap<u64, f32>,
    pub tag_alphas: HashMap<u64, f32>,
    pub last_frame_at: Option<Instant>,
}

impl Default for GridRuntime {
    fn default() -> Self {
        Self {
            hover_id: None,
            hover_started: None,
            hover_prefetch_sent: false,
            last_scroll_offset: 0.0,
            scrolling_until: None,
            last_load_more: None,
            heart_pops: HashMap::new(),
            hover_alphas: HashMap::new(),
            tag_alphas: HashMap::new(),
            last_frame_at: None,
        }
    }
}

pub enum GridAction {
    Select(Artwork, Rect),
    Enqueue(Artwork),
    ToggleBookmark(Artwork),
    CopyLink(Artwork),
    DownloadOriginal(Artwork),
    RemoveFromHistory(u64),
    LoadMore,
}

#[allow(clippy::too_many_arguments)]
pub fn render_masonry_grid(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    artworks: &[Artwork],
    scroll_seq: u64,
    ui_zoom: f32,
    target_card_width: f32,
    loading_more: bool,
    show_history_remove: bool,
    alpha_mul: f32,
    textures: &mut TextureManager,
    ctrl: &Controller,
    runtime: &mut GridRuntime,
) -> Option<GridAction> {
    let mut action: Option<GridAction> = None;
    let avail_width = (ui.available_width() - PADDING * 2.0).max(240.0);
    let target_col = (target_card_width * (ui_zoom / 100.0)).round();
    let cols = ((avail_width + GAP) / (target_col + GAP)).floor().max(1.0) as usize;
    let col_width = ((avail_width - GAP * (cols as f32 - 1.0)) / cols as f32).floor();

    let (rects, col_heights, total_height) =
        compute_masonry_layout(artworks, cols, col_width, loading_more);

    egui::ScrollArea::vertical()
        .id_salt(("main_masonry_scroll", scroll_seq))
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            action = draw_masonry_viewport(
                ui,
                ctx,
                artworks,
                &rects,
                &col_heights,
                col_width,
                total_height,
                viewport,
                loading_more,
                show_history_remove,
                alpha_mul,
                textures,
                ctrl,
                runtime,
            );
        });

    action
}

/// Inline masonry grid (no nested ScrollArea) used inside the Viewer's outer ScrollArea.
#[allow(clippy::too_many_arguments)]
pub fn render_masonry_grid_inline(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    artworks: &[Artwork],
    ui_zoom: f32,
    target_card_width: f32,
    loading_more: bool,
    alpha_mul: f32,
    textures: &mut TextureManager,
    ctrl: &Controller,
    runtime: &mut GridRuntime,
) -> Option<GridAction> {
    let avail_width = (ui.available_width() - PADDING * 2.0).max(240.0);
    let target_col = (target_card_width * (ui_zoom / 100.0)).round();
    let cols = ((avail_width + GAP) / (target_col + GAP)).floor().max(1.0) as usize;
    let col_width = ((avail_width - GAP * (cols as f32 - 1.0)) / cols as f32).floor();

    let (rects, col_heights, total_height) =
        compute_masonry_layout(artworks, cols, col_width, loading_more);

    let clip = ui.clip_rect();
    let next_top = ui.next_widget_position().y;
    let viewport = Rect::from_min_max(
        Pos2::new(0.0, (clip.min.y - next_top).max(0.0)),
        Pos2::new(ui.available_width(), (clip.max.y - next_top).max(0.0)),
    );

    draw_masonry_viewport(
        ui,
        ctx,
        artworks,
        &rects,
        &col_heights,
        col_width,
        total_height,
        viewport,
        loading_more,
        false,
        alpha_mul,
        textures,
        ctrl,
        runtime,
    )
}

fn compute_masonry_layout(
    artworks: &[Artwork],
    cols: usize,
    col_width: f32,
    loading_more: bool,
) -> (Vec<Rect>, Vec<f32>, f32) {
    let mut col_heights = vec![PADDING; cols];
    let mut rects: Vec<Rect> = Vec::with_capacity(artworks.len());
    for art in artworks {
        let mut shortest = 0usize;
        for i in 1..cols {
            if col_heights[i] < col_heights[shortest] {
                shortest = i;
            }
        }
        let ratio = if art.width > 0 {
            art.height as f32 / art.width as f32
        } else {
            1.33
        };
        let clamped_ratio = ratio.clamp(0.4, 2.6);
        let card_h = (col_width * clamped_ratio).round();
        let x = PADDING + shortest as f32 * (col_width + GAP);
        let y = col_heights[shortest];
        col_heights[shortest] = y + card_h + GAP;
        rects.push(Rect::from_min_size(Pos2::new(x, y), Vec2::new(col_width, card_h)));
    }

    let max_col_h = col_heights.iter().copied().fold(0.0f32, f32::max);
    let placeholder_h = (col_width * 1.25).round() + GAP;
    let total_height = max_col_h + PADDING + if loading_more { placeholder_h } else { 0.0 };
    (rects, col_heights, total_height)
}

#[allow(clippy::too_many_arguments)]
fn draw_masonry_viewport(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    artworks: &[Artwork],
    rects: &[Rect],
    col_heights: &[f32],
    col_width: f32,
    total_height: f32,
    viewport: Rect,
    loading_more: bool,
    show_history_remove: bool,
    alpha_mul: f32,
    textures: &mut TextureManager,
    ctrl: &Controller,
    runtime: &mut GridRuntime,
) -> Option<GridAction> {
    let mut action: Option<GridAction> = None;
    let (full_rect, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), total_height), Sense::hover());
    let origin = full_rect.min;

    let now = Instant::now();
    let dt = runtime
        .last_frame_at
        .map(|t| t.elapsed().as_secs_f32().clamp(0.001, 0.05))
        .unwrap_or(0.016);
    runtime.last_frame_at = Some(now);

    if (viewport.min.y - runtime.last_scroll_offset).abs() > 1.0 {
        runtime.last_scroll_offset = viewport.min.y;
        runtime.scrolling_until = Some(now + std::time::Duration::from_millis(150));
    }
    let is_scrolling = runtime.scrolling_until.is_some_and(|t| now < t);

    // Auto load-more when near bottom or when content fits inside viewport
    let near_bottom = (total_height > 0.0 && viewport.max.y >= total_height * 0.78)
        || (!artworks.is_empty() && total_height <= viewport.height() * 1.15);
    if near_bottom
        && !loading_more
        && runtime
            .last_load_more
            .is_none_or(|t| t.elapsed().as_millis() > 350)
    {
        runtime.last_load_more = Some(now);
        action = Some(GridAction::LoadMore);
    }

    let vis_top = (viewport.min.y - 600.0).max(0.0);
    let vis_bottom = viewport.max.y + 600.0;

    let mut hovered_any = false;
    let painter = ui.painter();

    for (art, rel_rect) in artworks.iter().zip(rects.iter()) {
        if rel_rect.max.y < vis_top || rel_rect.min.y > vis_bottom {
            continue;
        }
        let card_rect = rel_rect.translate(origin.to_vec2());
        let resp = ui.interact(card_rect, ui.id().with(("card", art.id)), Sense::click());
        let is_hovered = resp.hovered() || ui.rect_contains_pointer(card_rect);
        if is_hovered {
            hovered_any = true;
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }

        painter.rect(
            card_rect,
            Rounding::same(8.0),
            BG_SURFACE,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(38, 38, 38, 180)),
        );

        if let Some(p0) = art.pages.first() {
            let url = if !p0.medium.is_empty() {
                &p0.medium
            } else {
                &p0.square_medium
            };
            if let Some((tex_id, tex_size, fade)) =
                textures.get_or_request(ctx, art.id, 0, SizeTier::Medium, url)
            {
                let uv = cover_uv(tex_size, card_rect.size());
                let a = ((fade * alpha_mul) * 255.0).round() as u8;
                painter.image(
                    tex_id,
                    card_rect.shrink(1.0),
                    uv,
                    Color32::from_rgba_unmultiplied(255, 255, 255, a),
                );
            }
        }

        draw_badges(painter, card_rect, art);

        let mut show_tags = false;
        if is_hovered && !is_scrolling {
            if runtime.hover_id != Some(art.id) {
                runtime.hover_id = Some(art.id);
                runtime.hover_started = Some(now);
                runtime.hover_prefetch_sent = false;
            }
            if let Some(started) = runtime.hover_started {
                let elapsed = started.elapsed().as_millis();
                if elapsed >= 90 && !runtime.hover_prefetch_sent {
                    runtime.hover_prefetch_sent = true;
                    let count = if art.page_count > 1 { 3 } else { 1 };
                    let items: Vec<(CacheKey, String)> = art
                        .pages
                        .iter()
                        .take(count)
                        .enumerate()
                        .filter(|(_, p)| !p.large.is_empty())
                        .map(|(i, p)| {
                            (CacheKey::new(art.id, i as u32, SizeTier::Large), p.large.clone())
                        })
                        .collect();
                    ctrl.core.prefetcher.enqueue_hover_prefetch(items);
                }
                if elapsed >= 280 {
                    show_tags = true;
                } else {
                    ctx.request_repaint();
                }
            }
        }

        // Smooth 150ms hover overlay fade + 200ms tag slide-up
        let target_hover = if is_hovered { 1.0f32 } else { 0.0f32 };
        let h_alpha = runtime.hover_alphas.entry(art.id).or_insert(0.0);
        if (*h_alpha - target_hover).abs() > 0.005 {
            let step = dt / 0.15;
            if *h_alpha < target_hover {
                *h_alpha = (*h_alpha + step).min(1.0);
            } else {
                *h_alpha = (*h_alpha - step).max(0.0);
            }
            ctx.request_repaint();
        } else {
            *h_alpha = target_hover;
        }
        let hover_alpha = *h_alpha;

        let target_tag = if show_tags { 1.0f32 } else { 0.0f32 };
        let t_alpha = runtime.tag_alphas.entry(art.id).or_insert(0.0);
        if (*t_alpha - target_tag).abs() > 0.005 {
            let step = dt / 0.20;
            if *t_alpha < target_tag {
                *t_alpha = (*t_alpha + step).min(1.0);
            } else {
                *t_alpha = (*t_alpha - step).max(0.0);
            }
            ctx.request_repaint();
        } else {
            *t_alpha = target_tag;
        }
        let tag_alpha = *t_alpha;

        if hover_alpha > 0.01 {
            let grad_h = (card_rect.height() * 0.52).max(90.0).min(card_rect.height());
            let overlay_rect = Rect::from_min_max(
                Pos2::new(card_rect.min.x, card_rect.max.y - grad_h),
                card_rect.max,
            );
            paint_vertical_gradient(
                painter,
                overlay_rect,
                Color32::TRANSPARENT,
                Color32::from_rgba_unmultiplied(0, 0, 0, (235.0 * hover_alpha) as u8),
            );

            if tag_alpha > 0.02 && !art.tags.is_empty() && card_rect.height() >= 110.0 {
                let mut tx = card_rect.min.x + 8.0;
                let slide_y = (1.0 - tag_alpha) * 6.0;
                let ty = card_rect.max.y - 54.0 + slide_y;
                let ta = (tag_alpha * hover_alpha * 255.0).round() as u8;
                let tag_fg = Color32::from_rgba_unmultiplied(245, 245, 245, ta);
                let tag_bg = Color32::from_rgba_unmultiplied(0, 0, 0, (165.0 * tag_alpha * hover_alpha) as u8);
                for tag in art.tags.iter().take(3) {
                    let label = format!("#{}", tag.translated_name.as_deref().unwrap_or(&tag.name));
                    let galley = painter.layout_no_wrap(label, FontId::proportional(10.0), tag_fg);
                    let chip_w = galley.size().x + 8.0;
                    if tx + chip_w > card_rect.max.x - 8.0 {
                        break;
                    }
                    let chip_rect =
                        Rect::from_min_size(Pos2::new(tx, ty), Vec2::new(chip_w, 16.0));
                    painter.rect_filled(chip_rect, Rounding::same(4.0), tag_bg);
                    painter.galley(Pos2::new(tx + 4.0, ty + 2.0), galley, tag_fg);
                    tx += chip_w + 4.0;
                }
            }

            let ha = (hover_alpha * 255.0).round() as u8;
            let text_max_w = (card_rect.width() - 44.0).max(40.0);
            let title_col = Color32::from_rgba_unmultiplied(255, 255, 255, ha);
            let artist_col = Color32::from_rgba_unmultiplied(163, 163, 163, ha);
            let title_galley = painter.layout(
                art.title.clone(),
                FontId::proportional(12.0),
                title_col,
                text_max_w,
            );
            painter.galley(
                Pos2::new(card_rect.min.x + 8.0, card_rect.max.y - 34.0),
                title_galley,
                title_col,
            );
            let artist_galley = painter.layout_no_wrap(
                art.user_name.clone(),
                FontId::proportional(10.5),
                artist_col,
            );
            painter.galley(
                Pos2::new(card_rect.min.x + 8.0, card_rect.max.y - 18.0),
                artist_galley,
                artist_col,
            );

            let heart_center = Pos2::new(card_rect.max.x - 20.0, card_rect.max.y - 20.0);
            let heart_rect = Rect::from_center_size(heart_center, Vec2::splat(28.0));
            let heart_resp =
                ui.interact(heart_rect, ui.id().with(("heart", art.id)), Sense::click());

            let pop_scale = if let Some(t) = runtime.heart_pops.get(&art.id) {
                let e = t.elapsed().as_secs_f32();
                if e < 0.22 {
                    ctx.request_repaint();
                    1.0 + 0.20 * (std::f32::consts::PI * (e / 0.22)).sin()
                } else {
                    runtime.heart_pops.remove(&art.id);
                    1.0
                }
            } else {
                1.0
            };

            let bg = if art.is_bookmarked {
                Color32::from_rgba_unmultiplied(ROSE_500.r(), ROSE_500.g(), ROSE_500.b(), ha)
            } else if heart_resp.hovered() {
                Color32::from_rgba_unmultiplied(244, 63, 94, (210.0 * hover_alpha) as u8)
            } else {
                Color32::from_rgba_unmultiplied(0, 0, 0, (185.0 * hover_alpha) as u8)
            };
            painter.circle(
                heart_center,
                13.5 * pop_scale,
                bg,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(64, 64, 64, (200.0 * hover_alpha) as u8)),
            );
            paint_heart(
                painter,
                heart_center,
                6.0 * pop_scale,
                art.is_bookmarked,
                Color32::from_rgba_unmultiplied(255, 255, 255, ha),
            );

            let mut consumed_sub_click = false;
            if show_history_remove {
                let rm_center = Pos2::new(card_rect.min.x + 18.0, card_rect.min.y + 18.0);
                let rm_rect = Rect::from_center_size(rm_center, Vec2::splat(24.0));
                let rm_resp = ui.interact(
                    rm_rect,
                    ui.id().with(("hist_rm", art.id)),
                    Sense::click(),
                );
                let rm_bg = if rm_resp.hovered() {
                    Color32::from_rgba_unmultiplied(ROSE_500.r(), ROSE_500.g(), ROSE_500.b(), ha)
                } else {
                    Color32::from_rgba_unmultiplied(12, 12, 12, (200.0 * hover_alpha) as u8)
                };
                painter.circle(
                    rm_center,
                    11.0,
                    rm_bg,
                    Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(64, 64, 64, (200.0 * hover_alpha) as u8),
                    ),
                );
                paint_close_x(
                    painter,
                    rm_center,
                    3.8,
                    Color32::from_rgba_unmultiplied(255, 255, 255, ha),
                );
                if rm_resp.on_hover_text("Remove from history").clicked() {
                    consumed_sub_click = true;
                    action = Some(GridAction::RemoveFromHistory(art.id));
                }
            }

            if heart_resp.clicked() {
                runtime.heart_pops.insert(art.id, Instant::now());
                action = Some(GridAction::ToggleBookmark(art.clone()));
            } else if !consumed_sub_click && resp.clicked() {
                let mods = ctx.input(|i| i.modifiers);
                if mods.ctrl || mods.command {
                    action = Some(GridAction::Enqueue(art.clone()));
                } else {
                    action = Some(GridAction::Select(art.clone(), card_rect));
                }
            } else if resp.middle_clicked() {
                action = Some(GridAction::Enqueue(art.clone()));
            }
        } else if resp.clicked() {
            let mods = ctx.input(|i| i.modifiers);
            if mods.ctrl || mods.command {
                action = Some(GridAction::Enqueue(art.clone()));
            } else {
                action = Some(GridAction::Select(art.clone(), card_rect));
            }
        } else if resp.middle_clicked() {
            action = Some(GridAction::Enqueue(art.clone()));
        }

        resp.context_menu(|ui| {
            if ui.button("Add to Up Next").clicked() {
                action = Some(GridAction::Enqueue(art.clone()));
                ui.close_menu();
            }
            if ui.button("Copy Artwork Link").clicked() {
                action = Some(GridAction::CopyLink(art.clone()));
                ui.close_menu();
            }
            if ui.button("Download Original").clicked() {
                action = Some(GridAction::DownloadOriginal(art.clone()));
                ui.close_menu();
            }
            let bm_label = if art.is_bookmarked {
                "Remove Bookmark"
            } else {
                "Bookmark"
            };
            if ui.button(bm_label).clicked() {
                action = Some(GridAction::ToggleBookmark(art.clone()));
                ui.close_menu();
            }
        });
    }

    if !hovered_any && runtime.hover_id.is_some() {
        runtime.hover_id = None;
        runtime.hover_started = None;
        if runtime.hover_prefetch_sent {
            runtime.hover_prefetch_sent = false;
            ctrl.core.prefetcher.cancel_hover_prefetch();
        }
    }

    if loading_more {
        for (col, &y) in col_heights.iter().enumerate() {
            let x = PADDING + col as f32 * (col_width + GAP);
            let r = Rect::from_min_size(
                Pos2::new(x, y),
                Vec2::new(col_width, (col_width * 1.25).round()),
            )
            .translate(origin.to_vec2());
            painter.rect(r, Rounding::same(8.0), BG_SURFACE, Stroke::new(1.0, BORDER));
        }
    }

    action
}

fn draw_badges(painter: &egui::Painter, card_rect: Rect, art: &Artwork) {
    let mut rx = card_rect.max.x - 6.0;
    let ty = card_rect.min.y + 6.0;

    if art.is_ugoira {
        rx -= draw_pill(
            painter,
            rx,
            ty,
            "GIF",
            Color32::from_rgba_unmultiplied(14, 165, 233, 225),
            Color32::WHITE,
        ) + 4.0;
    }
    if art.page_count > 1 {
        let label = format!("{}P", art.page_count);
        rx -= draw_pill(
            painter,
            rx,
            ty,
            &label,
            Color32::from_rgba_unmultiplied(0, 0, 0, 195),
            Color32::WHITE,
        ) + 4.0;
    }
    if art.is_ai_generated {
        rx -= draw_pill(painter, rx, ty, "AI", AMBER_500, Color32::BLACK) + 4.0;
    }
    let r18 = art
        .tags
        .iter()
        .find_map(|t| {
            let n = t.name.to_uppercase();
            if n == "R-18G" {
                Some("R-18G")
            } else if n == "R-18" {
                Some("R-18")
            } else {
                None
            }
        });
    if let Some(label) = r18 {
        draw_pill(painter, rx, ty, label, ROSE_600, Color32::WHITE);
    }
}

fn draw_pill(
    painter: &egui::Painter,
    right_x: f32,
    top_y: f32,
    text: &str,
    bg: Color32,
    fg: Color32,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.0), fg);
    let w = galley.size().x + 8.0;
    let rect = Rect::from_min_size(Pos2::new(right_x - w, top_y), Vec2::new(w, 16.0));
    painter.rect_filled(rect, Rounding::same(4.0), bg);
    painter.galley(Pos2::new(rect.min.x + 4.0, rect.min.y + 2.0), galley, fg);
    w
}

/// Computes `object-fit: cover` UV coordinates so thumbnails fill cards cleanly without distortion.
pub fn cover_uv(tex_size: [usize; 2], target_size: Vec2) -> Rect {
    let tw = tex_size[0].max(1) as f32;
    let th = tex_size[1].max(1) as f32;
    let tex_aspect = tw / th;
    let box_aspect = (target_size.x / target_size.y.max(1.0)).max(0.01);

    if (tex_aspect - box_aspect).abs() < 0.01 {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    if tex_aspect > box_aspect {
        let frac = box_aspect / tex_aspect;
        let pad = (1.0 - frac) * 0.5;
        Rect::from_min_max(Pos2::new(pad, 0.0), Pos2::new(1.0 - pad, 1.0))
    } else {
        let frac = tex_aspect / box_aspect;
        let pad = (1.0 - frac) * 0.5;
        Rect::from_min_max(Pos2::new(0.0, pad), Pos2::new(1.0, 1.0 - pad))
    }
}

pub fn handle_grid_action(
    action: GridAction,
    ctx: &egui::Context,
    state: &mut UiState,
    ctrl: &Controller,
) {
    match action {
        GridAction::Select(art, rect) => {
            ctrl.open_artwork(state, art, 0, false, Some(rect));
        }
        GridAction::Enqueue(art) => {
            ctrl.enqueue_artwork(state, art);
            state.show_toast("Added to Up Next");
        }
        GridAction::ToggleBookmark(art) => {
            let was_bm = art.is_bookmarked;
            ctrl.toggle_bookmark(state, &art);
            state.show_toast(if was_bm { "Removed bookmark" } else { "Bookmarked" });
        }
        GridAction::CopyLink(art) => {
            ctx.copy_text(format!("https://www.pixiv.net/artworks/{}", art.id));
            state.show_toast("Copied artwork link");
        }
        GridAction::DownloadOriginal(art) => {
            ctrl.download_artwork_original(&art);
            state.show_toast("Downloading original...");
        }
        GridAction::RemoveFromHistory(illust_id) => {
            state.history_entries.retain(|e| e.artwork.id != illust_id);
            if state.feed_mode == FeedMode::History {
                state.raw_artworks.retain(|a| a.id != illust_id);
                state.filtered_artworks.retain(|a| a.id != illust_id);
            }
            let _ = ctrl.core.presets.delete_view_history_item(illust_id);
        }
        GridAction::LoadMore => {
            ctrl.load_more_feed(state);
        }
    }
}
