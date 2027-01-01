use resvg::tiny_skia;
use resvg::usvg;

/// Rasterizes an SVG byte slice into an `egui::ColorImage` at the requested height.
pub fn rasterize_svg(svg_bytes: &[u8], target_height: u32) -> Option<egui::ColorImage> {
    let opt = usvg::Options::default();
    let tree = usvg::Tree::from_data(svg_bytes, &opt).ok()?;
    let orig = tree.size();
    if orig.width() <= 0.0 || orig.height() <= 0.0 {
        return None;
    }

    let scale = target_height as f32 / orig.height();
    let width = ((orig.width() * scale).ceil() as u32).max(1);
    let height = target_height.max(1);

    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());

    let rgba = pixmap.take();
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        &rgba,
    ))
}

pub fn load_window_icon(svg_bytes: &[u8]) -> Option<egui::IconData> {
    let img = rasterize_svg(svg_bytes, 128)?;
    let rgba: Vec<u8> = img
        .pixels
        .iter()
        .flat_map(|c| [c.r(), c.g(), c.b(), c.a()])
        .collect();
    Some(egui::IconData {
        rgba,
        width: img.size[0] as u32,
        height: img.size[1] as u32,
    })
}
