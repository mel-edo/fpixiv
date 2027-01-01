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

pub fn paint_heart(painter: &Painter, center: Pos2, radius: f32, filled: bool, color: Color32) {
    let pts = [
        center + Vec2::new(0.0, radius * 0.85),
        center + Vec2::new(-radius * 0.95, -radius * 0.05),
        center + Vec2::new(-radius * 0.55, -radius * 0.72),
        center + Vec2::new(0.0, -radius * 0.32),
        center + Vec2::new(radius * 0.55, -radius * 0.72),
        center + Vec2::new(radius * 0.95, -radius * 0.05),
    ];
    if filled {
        painter.add(egui::Shape::convex_polygon(pts.to_vec(), color, Stroke::NONE));
    } else {
        let mut closed = pts.to_vec();
        closed.push(pts[0]);
        painter.add(egui::Shape::line(closed, Stroke::new(1.6, color)));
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
