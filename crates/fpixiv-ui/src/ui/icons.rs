use egui::{Color32, Painter, Pos2, Rect, Stroke, Vec2};

pub fn paint_reload(painter: &Painter, center: Pos2, radius: f32, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    let n = 18;
    let start_angle = -0.55f32;
    let end_angle = std::f32::consts::TAU - 1.15;
    let mut pts = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / (n - 1) as f32;
        let a = start_angle + (end_angle - start_angle) * t;
        pts.push(Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius));
    }
    painter.add(egui::Shape::line(pts, stroke));

    // Arrowhead at start_angle
    let tip = Pos2::new(
        center.x + start_angle.cos() * radius,
        center.y + start_angle.sin() * radius,
    );
    painter.line_segment([tip, tip + Vec2::new(-4.0, -0.5)], stroke);
    painter.line_segment([tip, tip + Vec2::new(0.5, -4.0)], stroke);
}

pub fn paint_user(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    painter.circle_stroke(center + Vec2::new(0.0, -3.2), 3.0, stroke);
    let arc_pts: Vec<Pos2> = (0..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let a = std::f32::consts::PI + t * std::f32::consts::PI;
            Pos2::new(center.x + a.cos() * 5.5, center.y + 5.8 + a.sin() * 3.6)
        })
        .collect();
    painter.add(egui::Shape::line(arc_pts, stroke));
}

pub fn paint_close_x(painter: &Painter, center: Pos2, half: f32, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    painter.line_segment(
        [center + Vec2::new(-half, -half), center + Vec2::new(half, half)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(half, -half), center + Vec2::new(-half, half)],
        stroke,
    );
}

pub fn paint_chevron_left(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    painter.line_segment(
        [center + Vec2::new(size * 0.35, -size), center + Vec2::new(-size * 0.45, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-size * 0.45, 0.0), center + Vec2::new(size * 0.35, size)],
        stroke,
    );
}

pub fn paint_chevron_right(painter: &Painter, center: Pos2, size: f32, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    painter.line_segment(
        [center + Vec2::new(-size * 0.35, -size), center + Vec2::new(size * 0.45, 0.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(size * 0.45, 0.0), center + Vec2::new(-size * 0.35, size)],
        stroke,
    );
}

pub fn paint_download(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    painter.line_segment(
        [center + Vec2::new(0.0, -6.0), center + Vec2::new(0.0, 2.5)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-3.5, -1.0), center + Vec2::new(0.0, 2.5)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(3.5, -1.0), center + Vec2::new(0.0, 2.5)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-5.5, 5.5), center + Vec2::new(5.5, 5.5)],
        stroke,
    );
}

pub fn paint_download_all(painter: &Painter, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.7, color);
    painter.line_segment(
        [center + Vec2::new(0.0, -6.5), center + Vec2::new(0.0, 1.5)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-3.5, -2.0), center + Vec2::new(0.0, 1.5)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(3.5, -2.0), center + Vec2::new(0.0, 1.5)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-5.5, 4.0), center + Vec2::new(5.5, 4.0)],
        stroke,
    );
    painter.line_segment(
        [center + Vec2::new(-4.0, 6.5), center + Vec2::new(4.0, 6.5)],
        stroke,
    );
}

pub fn paint_link(painter: &Painter, center: Pos2, color: Color32) {
    let s = Stroke::new(2.0, color);
    // Two distinct open horizontal chain links + center connecting bar
    let left_link = vec![
        center + Vec2::new(-1.5, -3.5),
        center + Vec2::new(-5.0, -3.5),
        center + Vec2::new(-6.8, -1.8),
        center + Vec2::new(-6.8, 1.8),
        center + Vec2::new(-5.0, 3.5),
        center + Vec2::new(-1.5, 3.5),
    ];
    let right_link = vec![
        center + Vec2::new(1.5, -3.5),
        center + Vec2::new(5.0, -3.5),
        center + Vec2::new(6.8, -1.8),
        center + Vec2::new(6.8, 1.8),
        center + Vec2::new(5.0, 3.5),
        center + Vec2::new(1.5, 3.5),
    ];
    painter.add(egui::Shape::line(left_link, s));
    painter.add(egui::Shape::line(right_link, s));
    painter.line_segment(
        [center + Vec2::new(-3.2, 0.0), center + Vec2::new(3.2, 0.0)],
        s,
    );
}

pub fn paint_keyboard(painter: &Painter, center: Pos2, color: Color32) {
    let rect = egui::Rect::from_center_size(center, Vec2::new(15.0, 10.0));
    painter.rect_stroke(rect, egui::Rounding::same(2.0), Stroke::new(1.3, color));
    let key_s = Stroke::new(1.3, color);
    for dx in [-4.5, -1.5, 1.5, 4.5] {
        painter.line_segment(
            [center + Vec2::new(dx - 0.6, -2.0), center + Vec2::new(dx + 0.6, -2.0)],
            key_s,
        );
    }
    painter.line_segment(
        [center + Vec2::new(-3.5, 1.8), center + Vec2::new(3.5, 1.8)],
        key_s,
    );
}

pub fn paint_heart(painter: &Painter, center: Pos2, radius: f32, filled: bool, color: Color32) {
    let pts = vec![
        center + Vec2::new(0.0, radius * 0.85),
        center + Vec2::new(-radius * 0.95, -radius * 0.05),
        center + Vec2::new(-radius * 0.55, -radius * 0.72),
        center + Vec2::new(0.0, -radius * 0.32),
        center + Vec2::new(radius * 0.55, -radius * 0.72),
        center + Vec2::new(radius * 0.95, -radius * 0.05),
    ];
    let mut closed = pts.clone();
    closed.push(pts[0]);
    if filled {
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::new(1.2, color)));
    } else {
        painter.add(egui::Shape::line(closed, Stroke::new(1.5, color)));
    }
}

/// Paints a smooth vertical alpha gradient quad using a 2-triangle mesh.
pub fn paint_vertical_gradient(painter: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_top(),
        uv: egui::epaint::WHITE_UV,
        color: top,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.right_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom,
    });
    mesh.vertices.push(egui::epaint::Vertex {
        pos: rect.left_bottom(),
        uv: egui::epaint::WHITE_UV,
        color: bottom,
    });
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Paints a left-aligned primary label and an optional right-aligned secondary label inside `rect`
/// with guaranteed non-overlapping clipped regions.
pub fn paint_split_row(
    painter: &Painter,
    rect: Rect,
    pad_x: f32,
    left: &str,
    left_color: Color32,
    right: Option<&str>,
    right_color: Color32,
    font_size: f32,
) {
    let left_font = egui::FontId::proportional(font_size);
    let right_font = egui::FontId::proportional((font_size - 0.5).max(10.0));

    if let Some(r_text) = right.filter(|s| !s.is_empty()) {
        let gap = 12.0;
        let max_right_w = ((rect.width() - pad_x * 2.0 - gap) * 0.48).max(60.0);
        let r_galley = painter.layout_no_wrap(r_text.to_owned(), right_font, right_color);
        let r_w = r_galley.size().x.min(max_right_w);
        let r_clip = Rect::from_min_max(
            Pos2::new(rect.max.x - pad_x - r_w, rect.min.y),
            Pos2::new(rect.max.x - pad_x, rect.max.y),
        );
        painter.with_clip_rect(r_clip).galley(
            Pos2::new(
                r_clip.max.x - r_galley.size().x.min(r_w),
                rect.center().y - r_galley.size().y * 0.5,
            ),
            r_galley,
            right_color,
        );

        let l_max_w = (rect.width() - pad_x * 2.0 - r_w - gap).max(40.0);
        let l_clip = Rect::from_min_max(
            Pos2::new(rect.min.x + pad_x, rect.min.y),
            Pos2::new(rect.min.x + pad_x + l_max_w, rect.max.y),
        );
        let l_galley = painter.layout_no_wrap(left.to_owned(), left_font, left_color);
        painter.with_clip_rect(l_clip).galley(
            Pos2::new(l_clip.min.x, rect.center().y - l_galley.size().y * 0.5),
            l_galley,
            left_color,
        );
    } else {
        let l_clip = Rect::from_min_max(
            Pos2::new(rect.min.x + pad_x, rect.min.y),
            Pos2::new(rect.max.x - pad_x, rect.max.y),
        );
        let l_galley = painter.layout_no_wrap(left.to_owned(), left_font, left_color);
        painter.with_clip_rect(l_clip).galley(
            Pos2::new(l_clip.min.x, rect.center().y - l_galley.size().y * 0.5),
            l_galley,
            left_color,
        );
    }
}
