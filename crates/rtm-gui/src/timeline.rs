//! The chart at the top of every page. A click on it goes back to that moment.

use crate::{chart, theme::palette};
use eframe::egui::{self, Align2, Sense, Stroke, TextStyle, Ui, vec2};
use rtm_engine::{Moment, Monitor};
use rtm_view::format;
use std::time::SystemTime;

const HEIGHT: f32 = 72.0;
const WINDOWS: [(usize, &str); 3] = [(120, "2 min"), (600, "10 min"), (3600, "1 hour")];

#[derive(Clone)]
pub struct Pinned {
    pub moment: Moment,
    pub cpu: f32,
    pub memory: f32,
}

#[derive(Default)]
pub struct Timeline {
    /// Position in `WINDOWS`.
    window: usize,
    pinned: Option<Pinned>,
}

impl Timeline {
    /// How many samples a chart shows.
    pub fn window(&self) -> usize {
        WINDOWS[self.window].0
    }

    pub fn pinned(&self) -> Option<&Pinned> {
        self.pinned.as_ref()
    }

    pub fn unpin(&mut self) {
        self.pinned = None;
    }

    pub fn show(&mut self, ui: &mut Ui, monitor: &Monitor) {
        let colors = palette(ui);
        let window = self.window();
        let size = vec2(ui.available_width(), HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 5.0, colors.well);
        chart::grid(&painter, rect, colors.grid);

        let step = rect.width() / window as f32;
        let hovered = response.hover_pos().map(|pos| {
            // Samples back from the newest one, which is at the right edge.
            (
                pos.x,
                ((rect.right() - pos.x) / step).round().max(0.0) as usize,
            )
        });
        let clicked = response.clicked();
        let pinned_at = self.pinned.as_ref().map(|pinned| pinned.moment.at);
        // The lock blocks sampling, so copy what is needed and draw the text later.
        let (found, pinned_back) = monitor.with_history(|history| {
            let (cpu, memory) = (history.cpu.values(), history.memory.values());
            chart::draw(
                &painter,
                rect,
                window,
                100.0,
                &[
                    chart::Line {
                        values: memory,
                        color: colors.memory,
                        filled: false,
                    },
                    chart::Line {
                        values: cpu,
                        color: colors.cpu,
                        filled: true,
                    },
                ],
            );
            let count = history.moments.len();
            let found = hovered.and_then(|(x, back)| {
                let index = count.checked_sub(back + 1)?;
                let pinned = Pinned {
                    moment: history.moments[index].clone(),
                    cpu: *cpu.get(index)?,
                    memory: *memory.get(index)?,
                };
                Some((x, pinned))
            });
            // The moments are in order of time, except after a clock change.
            let pinned_back = pinned_at.and_then(|at| {
                let index = history.moments.iter().rposition(|moment| moment.at == at)?;
                Some(count - 1 - index)
            });
            (found, pinned_back)
        });

        if let Some(back) = pinned_back.filter(|&back| back < window) {
            let x = rect.right() - back as f32 * step;
            painter.vline(
                x,
                rect.y_range(),
                Stroke::new(2.0, ui.visuals().text_color()),
            );
        }
        if let Some((x, pinned)) = found {
            let color = ui.visuals().weak_text_color();
            painter.vline(x, rect.y_range(), Stroke::new(1.0, color));
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(when(pinned.moment.at));
                ui.colored_label(colors.cpu, format!("CPU {}", format::percent(pinned.cpu)));
                ui.colored_label(
                    colors.memory,
                    format!("Memory {}", format::percent(pinned.memory)),
                );
                if let Some(top) = pinned.moment.top.first().filter(|top| top.cpu >= 0.1) {
                    ui.label(format!(
                        "Busiest: {}, {}",
                        top.text.name,
                        format::percent(top.cpu)
                    ));
                }
                ui.weak("Click to see what was running");
            });
            if clicked {
                self.pinned = Some(pinned);
            }
        } else if hovered.is_none() {
            let font = TextStyle::Small.resolve(ui.style());
            let hint = "Click a moment to see what was running then";
            let color = ui.visuals().weak_text_color();
            painter.text(
                rect.left_top() + vec2(8.0, 5.0),
                Align2::LEFT_TOP,
                hint,
                font,
                color,
            );
        }

        // The choice of range sits on the chart, so it costs no extra line.
        let corner =
            egui::Rect::from_min_size(rect.right_top() + vec2(-190.0, 3.0), vec2(186.0, 22.0));
        let mut overlay = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(corner)
                .layout(egui::Layout::right_to_left(egui::Align::Min)),
        );
        overlay.spacing_mut().button_padding = vec2(6.0, 1.0);
        overlay.spacing_mut().item_spacing.x = 2.0;
        for (index, (_, name)) in WINDOWS.iter().enumerate().rev() {
            let text = egui::RichText::new(*name).small();
            overlay.selectable_value(&mut self.window, index, text);
        }
    }
}

pub fn when(at: SystemTime) -> String {
    let age = SystemTime::now().duration_since(at).unwrap_or_default();
    format!("{} ago", format::ago(age))
}
