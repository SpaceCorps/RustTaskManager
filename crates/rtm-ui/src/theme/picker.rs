//! Personal appearance settings, shared by desktop and web.

use super::{
    Appearance, PRESETS, Preset,
    appearance::{Corners, hex},
    palette,
    palettes::rgb,
};
use crate::{chart, fonts, widgets::title};
use egui::{
    Align, Align2, Button, Color32, Frame, Layout, Rect, RichText, Role, Sense, Shape, Stroke,
    StrokeKind, TextStyle, ThemePreference, Ui, WidgetInfo, pos2, vec2,
};

const ACCENTS: [(&str, u32); 7] = [
    ("Violet", 0x6d3fd0),
    ("Indigo", 0x3b5bdb),
    ("Teal", 0x0b8a8f),
    ("Green", 0x2b8a3e),
    ("Amber", 0xd9730d),
    ("Rose", 0xd6336c),
    ("Slate", 0x495670),
];

impl Appearance {
    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let was = *self;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Appearance").font(fonts::strong(16.0)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("Reset")
                    .on_hover_text("Restore default appearance")
                    .clicked()
                {
                    *self = Self::default();
                }
            });
        });
        ui.add_space(4.0);
        self.gallery(ui);
        ui.add_space(5.0);
        ui.separator();
        ui.add_space(4.0);
        if ui.available_width() >= 635.0 {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(vec2(365.0, 0.0), Layout::top_down(Align::Min), |ui| {
                    self.controls(ui)
                });
                ui.add_space(10.0);
                ui.vertical(preview);
            });
        } else {
            self.controls(ui);
            ui.add_space(6.0);
            preview(ui);
        }
        if *self != was {
            self.apply(ui.ctx());
        }
    }

    fn gallery(&mut self, ui: &mut Ui) {
        const FEATURED: usize = 8;
        let id = ui.make_persistent_id("all themes");
        let mut expanded = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(id))
            .unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            title(ui, self.preset.name);
            let label = if expanded {
                "Show fewer".to_owned()
            } else {
                format!("All {} themes", PRESETS.len())
            };
            if ui.link(label).clicked() {
                expanded = !expanded;
                ui.ctx().data_mut(|d| d.insert_temp(id, expanded));
            }
        });
        let gap = ui.spacing().item_spacing.x;
        let columns = ((ui.available_width() + gap) / (126.0 + gap))
            .floor()
            .clamp(1.0, 4.0) as usize;
        let width = ((ui.available_width() + gap) / columns as f32 - gap).floor();
        let count = if expanded { PRESETS.len() } else { FEATURED };
        let current = self.preset;
        for (row, presets) in PRESETS[..count].chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                for (col, preset) in presets.iter().enumerate() {
                    // Keep the chosen theme visible when the gallery is collapsed.
                    let preset = if !expanded
                        && row * columns + col == FEATURED - 1
                        && !PRESETS[..FEATURED].contains(current)
                    {
                        current
                    } else {
                        preset
                    };
                    if tile(ui, width, preset, self.preset == preset) {
                        self.preset = preset;
                        self.accent = None;
                    }
                }
            });
        }
    }

    fn controls(&mut self, ui: &mut Ui) {
        title(ui, "Mode");
        choices(
            ui,
            &mut self.mode,
            &[
                (ThemePreference::System, "System"),
                (ThemePreference::Light, "Light"),
                (ThemePreference::Dark, "Dark"),
            ],
        );
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            title(ui, "Accent color");
            if let Some(color) = self.accent {
                ui.weak(format!("#{}", hex(color)));
                if ui.link("Use theme color").clicked() {
                    self.accent = None;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (name, value) in ACCENTS {
                let color = rgb(value);
                if swatch(ui, name, color, self.accent == Some(color)) {
                    self.accent = Some(color);
                }
            }
            let color = self.accent.unwrap_or(palette(ui).accent);
            let mut custom = [color.r(), color.g(), color.b()];
            let response = ui
                .color_edit_button_srgb(&mut custom)
                .on_hover_text("Custom accent color");
            if response.changed() {
                self.accent = Some(Color32::from_rgb(custom[0], custom[1], custom[2]));
            }
            response.labelled_by(ui.label("Custom").id);
        });
        ui.add_space(3.0);
        title(ui, "Density");
        choices(
            ui,
            &mut self.compact,
            &[(false, "Comfortable"), (true, "Compact")],
        );
        ui.add_space(3.0);
        title(ui, "Corners");
        choices(
            ui,
            &mut self.corners,
            &[
                (Corners::Sharp, "Sharp"),
                (Corners::Soft, "Soft"),
                (Corners::Round, "Round"),
            ],
        );
    }
}

fn choices<T: Copy + PartialEq>(ui: &mut Ui, current: &mut T, choices: &[(T, &str)]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for &(value, label) in choices {
            let selected = *current == value;
            let mut button = Button::new(label)
                .selected(selected)
                .min_size(vec2(62.0, 27.0));
            if selected {
                button = button.stroke(Stroke::new(1.5, palette(ui).accent));
            }
            if ui.add(button).clicked() {
                *current = value;
            }
        }
    });
}

fn tile(ui: &mut Ui, width: f32, preset: &'static Preset, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, preset.name));
    if ui.is_rect_visible(rect) {
        let p = palette(ui);
        let sample = Appearance {
            preset,
            ..Appearance::default()
        }
        .colors(ui.visuals().dark_mode);
        let edge = if selected {
            Stroke::new(2.0, p.accent)
        } else if response.hovered() || response.has_focus() {
            Stroke::new(1.0, p.accent)
        } else {
            Stroke::new(1.0, p.line)
        };
        let painter = ui.painter();
        painter.rect(rect, p.control, sample.page, edge, StrokeKind::Inside);
        let left = rect.left() + 12.0;
        painter.text(
            pos2(left, rect.top() + 8.0),
            Align2::LEFT_TOP,
            preset.name,
            fonts::strong(13.0),
            ui.visuals().text_color(),
        );
        for (i, color) in [sample.accent, sample.memory, sample.gpu, sample.heat(0.65)]
            .into_iter()
            .enumerate()
        {
            let w = ((width - 30.0) / 4.0).min(30.0);
            let chip = Rect::from_min_size(
                pos2(left + i as f32 * (w + 2.0), rect.bottom() - 21.0),
                vec2(w, 10.0),
            );
            painter.rect_filled(chip, 2, color);
        }
        if selected {
            check(ui, rect.right_top() + vec2(-15.0, 16.0), p.accent);
        }
    }
    response.clicked()
}

fn swatch(ui: &mut Ui, name: &str, color: Color32, selected: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, name));
    let center = rect.center();
    ui.painter().circle_filled(center, 11.0, color);
    if selected || response.has_focus() || response.hovered() {
        ui.painter()
            .circle_stroke(center, 13.5, Stroke::new(1.5, ui.visuals().text_color()));
    }
    if selected {
        check(ui, center, Color32::WHITE);
    }
    response.on_hover_text(name).clicked()
}

fn check(ui: &Ui, at: egui::Pos2, color: Color32) {
    ui.painter().add(Shape::line(
        vec![
            at + vec2(-5.0, 0.0),
            at + vec2(-1.0, 4.0),
            at + vec2(6.0, -4.0),
        ],
        Stroke::new(2.0, color),
    ));
}

fn preview(ui: &mut Ui) {
    let p = palette(ui);
    title(ui, "Preview");
    Frame::NONE
        .fill(p.page)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(p.card)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                chart::key(ui, p.cpu, "CPU");
                chart::key(ui, p.memory, "Memory");
            });
            let (rect, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::hover());
            chart::grid(ui.painter(), rect, p.grid);
            let lines = [
                chart::Line {
                    values: &[
                        12., 20., 15., 32., 25., 77., 50., 28., 36., 20., 31., 65., 42., 33.,
                    ],
                    color: p.cpu,
                    filled: true,
                },
                chart::Line {
                    values: &[
                        44., 44., 43., 44., 49., 49., 52., 51., 50., 50., 50., 57., 56., 55.,
                    ],
                    color: p.memory,
                    filled: false,
                },
            ];
            chart::draw(ui.painter(), rect, 14, 100.0, &lines);
            chart::border(ui.painter(), rect, p.cpu);
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            let font = TextStyle::Body.resolve(ui.style());
            let text = ui.visuals().text_color();
            for (name, cpu) in [("Browser", 24), ("Terminal", 7), ("Files", 2)] {
                let (row, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), p.row), Sense::hover());
                let cell =
                    Rect::from_min_size(row.right_top() - vec2(64.0, 0.0), vec2(64.0, p.row));
                ui.painter()
                    .rect_filled(cell, 0, p.heat((cpu as f32 / 30.0).sqrt()));
                ui.painter().text(
                    row.left_center(),
                    Align2::LEFT_CENTER,
                    name,
                    font.clone(),
                    text,
                );
                ui.painter().text(
                    row.right_center() - vec2(7.0, 0.0),
                    Align2::RIGHT_CENTER,
                    format!("{cpu}%"),
                    font.clone(),
                    text,
                );
            }
        });
}
