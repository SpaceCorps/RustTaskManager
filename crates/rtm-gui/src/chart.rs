//! Draws tracks as charts. The newest sample is always at the right edge.

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2};
use rtm_view::chart::columns;

pub struct Line<'a> {
    pub values: &'a [f32],
    pub color: Color32,
    /// Fills the area below the line.
    pub filled: bool,
}

/// `window` is how many samples fit across the chart, and `limit` is the value
/// at its top.
pub fn draw(painter: &Painter, rect: Rect, window: usize, limit: f32, lines: &[Line<'_>]) {
    for line in lines {
        let visible = &line.values[line.values.len().saturating_sub(window)..];
        // One column per point on the screen. More would not be visible.
        let width = rect.width() * visible.len() as f32 / window as f32;
        let columns = columns(visible, (width as usize).max(2));
        if columns.is_empty() {
            continue;
        }
        let step = width / columns.len() as f32;
        let height = |value: f32| rect.bottom() - (value / limit).clamp(0.0, 1.0) * rect.height();
        let x = |index: usize| rect.right() - (columns.len() - 1 - index) as f32 * step;

        // One mesh for the whole area, which costs a single draw call.
        let mut mesh = Mesh::default();
        let mut points = Vec::with_capacity(columns.len());
        for (index, &(low, high)) in columns.iter().enumerate() {
            let x = x(index);
            let top = pos2(x, height(high));
            points.push(top);
            // A faint area down to the axis, and the range of the column on it.
            let area = line
                .color
                .gamma_multiply(if line.filled { 0.16 } else { 0.0 });
            let range = line.color.gamma_multiply(0.35);
            strip(&mut mesh, index, top, pos2(x, rect.bottom()), area, 0);
            strip(&mut mesh, index, top, pos2(x, height(low)), range, 2);
        }
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(points, Stroke::new(1.4, line.color)));
    }
}

/// Adds one step of a filled band. Each step has four corners, two for each of
/// the two bands, and joins the corners of the step before.
fn strip(mesh: &mut Mesh, index: usize, top: Pos2, bottom: Pos2, color: Color32, band: u32) {
    let corner = index as u32 * 4 + band;
    mesh.colored_vertex(top, color);
    mesh.colored_vertex(bottom, color);
    if index > 0 {
        let before = corner - 4;
        mesh.add_triangle(before, before + 1, corner);
        mesh.add_triangle(before + 1, corner, corner + 1);
    }
}

/// Horizontal lines at a quarter, a half and three quarters.
pub fn grid(painter: &Painter, rect: Rect, color: Color32) {
    for part in [0.25, 0.5, 0.75] {
        let y = painter.round_to_pixel_center(rect.top() + rect.height() * part);
        painter.hline(rect.x_range(), y, Stroke::new(1.0, color));
    }
}
