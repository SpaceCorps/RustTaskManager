//! The symbols of the app, drawn as lines so that they are sharp at any size.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2, vec2};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
pub enum Glyph {
    Menu,
    Processes,
    Performance,
    History,
    Ports,
    Users,
    Details,
    Settings,
    Search,
    Run,
    End,
    View,
    More,
}

impl Glyph {
    /// Draws the symbol in the middle of `rect`. The shapes below are made for a
    /// square of 20 by 20 points.
    pub fn draw(self, painter: &Painter, rect: Rect, size: f32, color: Color32) {
        let scale = size / 20.0;
        let origin = rect.center() - Vec2::splat(size / 2.0);
        let at = |x: f32, y: f32| origin + vec2(x, y) * scale;
        let stroke = Stroke::new((1.3 * scale).max(1.0), color);
        let line = |points: &[(f32, f32)]| {
            let points = points.iter().map(|&(x, y)| at(x, y)).collect();
            painter.add(Shape::line(points, stroke));
        };
        let circle = |x: f32, y: f32, radius: f32| {
            painter.circle_stroke(at(x, y), radius * scale, stroke);
        };
        let dot = |x: f32, y: f32| {
            painter.circle_filled(at(x, y), 1.2 * scale, color);
        };
        let frame = |left: f32, top: f32, right: f32, bottom: f32| {
            let rect = Rect::from_min_max(at(left, top), at(right, bottom));
            painter.rect_stroke(rect, 2.0 * scale, stroke, StrokeKind::Middle);
        };
        let arc = |center: (f32, f32), radius: f32, from: f32, to: f32| {
            let points = (0..=16).map(|step| {
                let angle = (from + (to - from) * step as f32 / 16.0) * TAU;
                at(center.0, center.1) + Vec2::angled(angle) * radius * scale
            });
            painter.add(Shape::line(points.collect(), stroke));
        };
        match self {
            Self::Menu => {
                for y in [5.0, 10.0, 15.0] {
                    line(&[(3.0, y), (17.0, y)]);
                }
            }
            Self::Processes => {
                frame(3.0, 3.0, 9.0, 17.0);
                frame(11.5, 3.0, 17.0, 8.5);
                frame(11.5, 11.0, 17.0, 17.0);
            }
            Self::Performance => {
                frame(2.5, 3.5, 17.5, 16.5);
                line(&[
                    (5.0, 10.5),
                    (7.5, 10.5),
                    (9.0, 6.5),
                    (11.0, 13.5),
                    (12.5, 10.5),
                    (15.0, 10.5),
                ]);
            }
            Self::History => {
                arc((10.0, 10.0), 7.0, -0.42, 0.42);
                line(&[(3.2, 3.8), (3.2, 7.4), (6.8, 7.4)]);
                line(&[(10.0, 6.0), (10.0, 10.5), (13.0, 12.0)]);
            }
            Self::Ports => {
                circle(10.0, 4.5, 2.2);
                circle(4.5, 15.0, 2.2);
                circle(15.5, 15.0, 2.2);
                line(&[(10.0, 6.7), (10.0, 10.0)]);
                line(&[(4.5, 12.8), (4.5, 10.0), (15.5, 10.0), (15.5, 12.8)]);
            }
            Self::Users => {
                circle(7.0, 6.5, 2.8);
                line(&[(2.0, 16.0), (12.0, 16.0)]);
                arc((7.0, 16.0), 5.0, 0.5, 1.0);
                circle(14.0, 7.5, 2.1);
                arc((13.5, 15.5), 4.4, 0.78, 1.0);
                line(&[(14.5, 15.5), (17.9, 15.5)]);
            }
            Self::Details => {
                for y in [5.0, 10.0, 15.0] {
                    dot(3.5, y);
                    line(&[(6.5, y), (17.0, y)]);
                }
            }
            Self::Settings => {
                circle(10.0, 10.0, 2.6);
                circle(10.0, 10.0, 5.6);
                for step in 0..8 {
                    let direction = Vec2::angled(step as f32 / 8.0 * TAU);
                    let from = at(10.0, 10.0) + direction * 5.6 * scale;
                    let to = at(10.0, 10.0) + direction * 7.8 * scale;
                    painter.line_segment([from, to], Stroke::new(stroke.width * 1.8, color));
                }
            }
            Self::Search => {
                circle(8.5, 8.5, 5.0);
                line(&[(12.2, 12.2), (17.0, 17.0)]);
            }
            Self::Run => {
                line(&[
                    (10.0, 17.0),
                    (4.5, 17.0),
                    (3.0, 15.5),
                    (3.0, 4.5),
                    (4.5, 3.0),
                    (15.5, 3.0),
                    (17.0, 4.5),
                    (17.0, 9.0),
                ]);
                line(&[(3.0, 7.0), (17.0, 7.0)]);
                line(&[(15.0, 11.5), (15.0, 18.5)]);
                line(&[(11.5, 15.0), (18.5, 15.0)]);
            }
            Self::End => {
                circle(10.0, 10.0, 7.0);
                line(&[(5.1, 5.1), (14.9, 14.9)]);
            }
            Self::View => {
                line(&[(3.0, 5.0), (17.0, 5.0)]);
                line(&[(7.0, 10.0), (17.0, 10.0)]);
                line(&[(7.0, 15.0), (17.0, 15.0)]);
                line(&[(3.5, 5.0), (3.5, 15.0), (5.0, 15.0)]);
                line(&[(3.5, 10.0), (5.0, 10.0)]);
            }
            Self::More => {
                for x in [4.5, 10.0, 15.5] {
                    dot(x, 10.0);
                }
            }
        }
    }
}

/// An arrow head without a shaft. `direction` points where the tip points.
pub fn chevron(painter: &Painter, center: Pos2, direction: Vec2, color: Color32) {
    let across = direction.rot90();
    let points = [
        center - direction * 2.0 - across * 4.0,
        center + direction * 2.0,
        center - direction * 2.0 + across * 4.0,
    ];
    painter.add(Shape::line(points.to_vec(), Stroke::new(1.3, color)));
}

/// Stands for a program without an icon: a small window.
pub fn program(painter: &Painter, rect: Rect, line: Color32, fill: Color32) {
    let window = rect.shrink2(vec2(1.0, 2.0));
    painter.rect(
        window,
        1.5,
        fill,
        Stroke::new(1.0, line),
        StrokeKind::Inside,
    );
    let y = window.top() + 3.5;
    let bar = Stroke::new(1.0, line);
    painter.line_segment([pos2(window.left(), y), pos2(window.right(), y)], bar);
}
