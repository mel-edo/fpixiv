use egui::Color32;

pub const BG_BASE: Color32 = Color32::from_rgb(10, 10, 10);       // neutral-950
pub const BG_SURFACE: Color32 = Color32::from_rgb(23, 23, 23);    // neutral-900
pub const BG_ELEVATED: Color32 = Color32::from_rgb(38, 38, 38);   // neutral-800
pub const BORDER: Color32 = Color32::from_rgb(38, 38, 38);        // neutral-800
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(64, 64, 64);  // neutral-700

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(245, 245, 245); // neutral-100
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(163, 163, 163); // neutral-400
pub const TEXT_MUTED: Color32 = Color32::from_rgb(115, 115, 115);   // neutral-500

pub const SKY_500: Color32 = Color32::from_rgb(14, 165, 233);
pub const SKY_400: Color32 = Color32::from_rgb(56, 189, 248);
pub const ROSE_500: Color32 = Color32::from_rgb(244, 63, 94);
pub const ROSE_600: Color32 = Color32::from_rgb(225, 29, 72);
pub const AMBER_500: Color32 = Color32::from_rgb(245, 158, 11);
pub const AMBER_300: Color32 = Color32::from_rgb(252, 211, 77);
pub const EMERALD_400: Color32 = Color32::from_rgb(52, 211, 153);
pub const INDIGO_300: Color32 = Color32::from_rgb(165, 180, 252);

pub fn apply_dark_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();
    style.visuals.panel_fill = BG_BASE;
    style.visuals.window_fill = BG_SURFACE;
    style.visuals.extreme_bg_color = BG_BASE;
    style.visuals.faint_bg_color = BG_SURFACE;
    style.visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_SECONDARY);
    style.visuals.widgets.inactive.bg_fill = BG_SURFACE;
    style.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.hovered.bg_fill = BG_ELEVATED;
    style.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, BORDER_LIGHT);
    style.visuals.widgets.active.bg_fill = SKY_500;
    style.visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(14, 165, 233, 60);
    style.visuals.selection.stroke = egui::Stroke::new(1.0, SKY_400);
    style.visuals.window_rounding = egui::Rounding::same(12.0);
    style.visuals.menu_rounding = egui::Rounding::same(8.0);
    style.visuals.widgets.inactive.rounding = egui::Rounding::same(7.0);
    style.visuals.widgets.hovered.rounding = egui::Rounding::same(7.0);
    style.visuals.widgets.active.rounding = egui::Rounding::same(7.0);
    style.spacing.button_padding = egui::Vec2::new(10.0, 5.0);
    style.spacing.item_spacing = egui::Vec2::new(8.0, 6.0);
    style.spacing.interact_size = egui::Vec2::new(36.0, 26.0);
    style.spacing.scroll.bar_width = 7.0;
    ctx.set_style(style);
}
