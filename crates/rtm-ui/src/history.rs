//! The last hour of the computer. A click on the chart goes back to that moment.

use crate::{
    chart,
    glyph::program,
    icons::Icons,
    theme::palette,
    widgets::{
        Heading, PAD, adjustable, cell, heading, narrow, needed, number, sideways, title, underline,
    },
};
use egui::{self, Align, Image, Label, RichText, Sense, Stroke, Ui, Vec2, vec2};
use egui_extras::{Column, TableBuilder};
use rtm_history::Moment;
use rtm_model::Snapshot;
use rtm_source::Source;
use rtm_view::format;
use std::time::SystemTime;

const HEIGHT: f32 = 170.0;
const WINDOWS: [(usize, &str); 3] = [(120, "2 minutes"), (600, "10 minutes"), (3600, "1 hour")];

#[derive(Clone)]
struct Pinned {
    moment: Moment,
    cpu: f32,
    memory: f32,
}

#[derive(Default)]
pub struct Timeline {
    /// Position in `WINDOWS`.
    window: usize,
    pinned: Option<Pinned>,
}

impl Timeline {
    pub fn show(
        &mut self,
        ui: &mut Ui,
        snapshot: &Snapshot,
        source: &dyn Source,
        icons: &mut dyn Icons,
    ) {
        ui.horizontal_wrapped(|ui| {
            for (index, (_, name)) in WINDOWS.iter().enumerate() {
                ui.selectable_value(&mut self.window, index, *name);
            }
            // A narrow window has no room for the key beside the choice.
            if narrow(ui) {
                ui.end_row();
            } else {
                ui.add_space(12.0);
            }
            for (name, color) in [("CPU", palette(ui).cpu), ("Memory", palette(ui).memory)] {
                chart::key(ui, color, name);
            }
        });
        ui.add_space(4.0);
        self.chart(ui, source);
        ui.add_space(10.0);
        // Without a choice, the page shows the newest moment.
        let shown = self.pinned.clone().or_else(|| {
            source.with_history(|history| {
                Some(Pinned {
                    moment: history.moments.back()?.clone(),
                    cpu: *history.cpu.values().last()?,
                    memory: *history.memory.values().last()?,
                })
            })
        });
        let Some(shown) = shown else {
            ui.weak("The first moments appear in a second.");
            return;
        };
        let mut back = false;
        ui.horizontal_wrapped(|ui| {
            if self.pinned.is_some() {
                let at = when(source.now(), shown.moment.at);
                title(ui, &format!("What was running {at}"));
                ui.weak(format!(
                    "CPU {}, memory {}",
                    format::percent(shown.cpu),
                    format::percent(shown.memory)
                ));
                if narrow(ui) {
                    back = ui.button("Back to now").clicked();
                } else {
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        back = ui.button("Back to now").clicked();
                    });
                }
            } else {
                title(ui, "Running now");
                ui.weak("Click a moment in the chart to see what was running then.");
            }
        });
        if back || (self.pinned.is_some() && ui.input(|input| input.key_pressed(egui::Key::Escape)))
        {
            self.pinned = None;
        }
        ui.add_space(4.0);
        table(ui, snapshot, &shown, icons);
    }

    fn chart(&mut self, ui: &mut Ui, source: &dyn Source) {
        let colors = palette(ui);
        let window = WINDOWS[self.window].0;
        let size = vec2(ui.available_width(), HEIGHT);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let painter = ui.painter_at(rect);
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
        let (found, pinned_back) = source.with_history(|history| {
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
                ui.label(when(source.now(), pinned.moment.at));
                ui.colored_label(colors.cpu, format!("CPU {}", format::percent(pinned.cpu)));
                ui.colored_label(
                    colors.memory,
                    format!("Memory {}", format::percent(pinned.memory)),
                );
                if let Some(top) = pinned.moment.top.first().filter(|top| top.cpu >= 0.1) {
                    ui.label(format!(
                        "Busiest: {}, {}",
                        top.text.title(),
                        format::percent(top.cpu)
                    ));
                }
                ui.weak("Click to see what was running");
            });
            if clicked {
                self.pinned = Some(pinned);
            }
        }
        chart::border(ui.painter(), rect, colors.cpu);
    }
}

/// The busiest and the largest processes of a moment.
fn table(ui: &mut Ui, snapshot: &Snapshot, shown: &Pinned, icons: &mut dyn Icons) {
    let row_height = palette(ui).row;
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let height = 30.0;
    let (name, width) = if narrow(ui) {
        (160.0, 750.0)
    } else {
        (320.0, 890.0)
    };
    sideways(ui, "history", width, |ui| {
        underline(ui, ui.cursor().top() + height);
        let mut widths = 0.0;
        TableBuilder::new(ui)
            .id_salt("history")
            .striped(false)
            .cell_margin(vec2(PAD, 0.0))
            .auto_shrink(false)
            .cell_layout(egui::Layout::left_to_right(Align::Center))
            .column(adjustable(name, 80.0))
            .column(adjustable(80.0, 40.0))
            .column(adjustable(92.0, 40.0))
            .column(adjustable(100.0, 40.0))
            .column(adjustable(110.0, 40.0))
            .column(Column::remainder().clip(true))
            .header(height, |mut header| {
                for name in ["Name", "PID", "CPU", "Memory", "Now", "Command line"] {
                    heading(
                        &mut header,
                        &Heading {
                            name,
                            total: None,
                            right: matches!(name, "PID" | "CPU" | "Memory"),
                            sorted: None,
                            sortable: false,
                            resizable: name != "Command line",
                        },
                    );
                }
            })
            .body(|body| {
                widths = needed(body.widths(), 80.0);
                let top = &shown.moment.top;
                body.rows(row_height, top.len(), |mut ui| {
                    let usage = &top[ui.index()];
                    cell(&mut ui, true, |ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                        if let Some(texture) = icons.get(&usage.text.path) {
                            Image::from_texture(texture).paint_at(ui, rect);
                        } else {
                            let fill = palette(ui).heat(0.5);
                            let line = ui.visuals().weak_text_color();
                            program(ui.painter(), rect.shrink(1.0), line, fill);
                        }
                        ui.add_space(8.0);
                        ui.add(Label::new(usage.text.title()).truncate());
                    });
                    number(&mut ui, Some(&usage.key.pid.to_string()), None);
                    let share = (usage.cpu / 60.0).sqrt();
                    number(&mut ui, Some(&format::percent(usage.cpu)), Some(share));
                    let share = usage.memory as f32 / snapshot.memory.total.max(1) as f32;
                    let memory = format::bytes(usage.memory);
                    number(&mut ui, Some(&memory), Some((share * 3.0).sqrt()));
                    cell(&mut ui, true, |ui| {
                        let running = snapshot.find(usage.key).is_some();
                        ui.weak(if running { "Still running" } else { "Exited" });
                    });
                    ui.col(|ui| {
                        ui.add(Label::new(RichText::new(&usage.text.command).weak()).truncate());
                    });
                });
            });
        widths
    });
}

fn when(now: SystemTime, at: SystemTime) -> String {
    let age = now.duration_since(at).unwrap_or_default();
    format!("{} ago", format::ago(age))
}
