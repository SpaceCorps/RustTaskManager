//! Draws tracks as charts. The newest sample is always at the right edge.

use egui::{Color32, Mesh, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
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
        let Some((mesh, points)) = geometry(rect, window, limit, line) else {
            continue;
        };
        painter.add(Shape::mesh(mesh));
        painter.add(Shape::line(points, Stroke::new(1.4, line.color)));
    }
}

fn geometry(rect: Rect, window: usize, limit: f32, line: &Line<'_>) -> Option<(Mesh, Vec<Pos2>)> {
    let visible = &line.values[line.values.len().saturating_sub(window)..];
    // One column per point on the screen. More would not be visible.
    let width = rect.width() * visible.len() as f32 / window as f32;
    let columns = columns(visible, (width as usize).max(2));
    // The first sample has vertices but no triangles. An empty index
    // buffer would panic in wgpu when the Performance page opens.
    if columns.len() < 2 {
        return None;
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
            .gamma_multiply(if line.filled { 0.22 } else { 0.0 });
        let range = line.color.gamma_multiply(0.35);
        strip(&mut mesh, index, top, pos2(x, rect.bottom()), area, 0);
        strip(&mut mesh, index, top, pos2(x, height(low)), range, 2);
    }
    Some((mesh, points))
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

/// Fine lines in both directions.
pub fn grid(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    // About as large as a finger, but always an even part of the chart.
    let count = |length: f32| (length / 28.0).round().clamp(2.0, 20.0) as usize;
    let rows = count(rect.height()).min(10);
    for row in 1..rows {
        let y = rect.top() + rect.height() * row as f32 / rows as f32;
        painter.hline(rect.x_range(), painter.round_to_pixel_center(y), stroke);
    }
    let columns = count(rect.width());
    for column in 1..columns {
        let x = rect.left() + rect.width() * column as f32 / columns as f32;
        painter.vline(painter.round_to_pixel_center(x), rect.y_range(), stroke);
    }
}

/// A border in the color of the resource.
pub fn border(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.0, color.gamma_multiply(0.75));
    painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
}

/// Explains a color.
pub fn key(ui: &mut Ui, color: Color32, name: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 10.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 2.0, color.gamma_multiply(0.25));
    border(ui.painter(), rect, color);
    ui.weak(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_waits_for_a_segment() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(60.0, 40.0));
        let chart = |values: &[f32]| {
            let line = Line {
                values,
                color: Color32::WHITE,
                filled: true,
            };
            geometry(rect, 60, 100.0, &line)
        };
        assert!(chart(&[]).is_none());
        assert!(chart(&[50.0]).is_none());
        let (mesh, points) = chart(&[50.0, 75.0]).unwrap();
        assert_eq!(points.len(), 2);
        assert!(!mesh.indices.is_empty());
    }
}
