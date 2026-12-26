//! A page for every part of the computer, with a small chart of each at the left.

use crate::{
    chart::{self, Line},
    theme::palette,
    widgets::{fact, title},
};
use eframe::egui::{
    Align, Align2, Color32, FontId, Label, Layout, Panel, Rect, RichText, Role, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};
use rtm_engine::{DeviceTrack, History, Monitor};
use rtm_model::{Device, Snapshot, percent};
use rtm_view::{
    chart::{byte_limit, peak},
    format,
};
use std::{sync::Arc, time::SystemTime};

/// Samples in a chart.
const WINDOW: usize = 60;
/// Quiet devices should look quiet, so the axis never gets smaller than this.
const SMALLEST_AXIS: f32 = 128.0 * 1024.0;
const LARGE: f32 = 20.0;

#[derive(Clone, Default, PartialEq)]
enum Part {
    #[default]
    Cpu,
    Memory,
    Disk(Arc<str>),
    Network(Arc<str>),
}

pub struct Performance {
    part: Part,
    /// One chart for each logical CPU, instead of one for all.
    cores: bool,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            part: Part::Cpu,
            cores: true,
        }
    }
}

impl Performance {
    pub fn view_menu(&mut self, ui: &mut Ui) {
        ui.radio_value(&mut self.cores, true, "Logical processors");
        ui.radio_value(&mut self.cores, false, "Overall utilization");
    }

    pub fn show(&mut self, ui: &mut Ui, snapshot: &Snapshot, monitor: &Monitor) {
        let gone = |devices: &[Device], name| devices.iter().all(|device| device.name != name);
        match &self.part {
            Part::Disk(name) if gone(&snapshot.disks, name.clone()) => self.part = Part::Cpu,
            Part::Network(name) if gone(&snapshot.networks, name.clone()) => self.part = Part::Cpu,
            _ => {}
        }
        Panel::left("parts")
            .resizable(false)
            .show_separator_line(false)
            .exact_size(236.0)
            .frame(eframe::egui::Frame::NONE)
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    self.parts(ui, snapshot, monitor);
                });
            });
        ScrollArea::vertical()
            .id_salt("part")
            .auto_shrink(false)
            .show(ui, |ui| {
                // Leaves room for the scroll bar.
                ui.set_width(ui.available_width() - 14.0);
                let seconds = monitor.settings().interval.as_secs_f32() * WINDOW as f32;
                let page = Page {
                    snapshot,
                    monitor,
                    span: format!("{seconds:.0} seconds"),
                };
                match self.part.clone() {
                    Part::Cpu => page.cpu(ui, self.cores),
                    Part::Memory => page.memory(ui),
                    Part::Disk(name) => page.disk(ui, &name),
                    Part::Network(name) => page.network(ui, &name),
                }
                ui.add_space(16.0);
            });
    }

    fn parts(&mut self, ui: &mut Ui, snapshot: &Snapshot, monitor: &Monitor) {
        let colors = palette(ui);
        let mut parts = vec![
            (
                Part::Cpu,
                "CPU".to_owned(),
                format::percent(snapshot.cpu),
                colors.cpu,
            ),
            (
                Part::Memory,
                "Memory".to_owned(),
                format!(
                    "{} of {} ({:.0}%)",
                    format::bytes(snapshot.memory.used),
                    format::bytes(snapshot.memory.total),
                    snapshot.memory_percent()
                ),
                colors.memory,
            ),
        ];
        for disk in &snapshot.disks {
            let detail = disk.active.map_or_else(
                || format::rate(disk.input + disk.output),
                |active| format!("{active:.0}% active"),
            );
            let part = Part::Disk(Arc::clone(&disk.name));
            parts.push((part, format!("Disk {}", disk.name), detail, colors.disk));
        }
        for network in &snapshot.networks {
            let detail = format!(
                "S: {}  R: {}",
                format::rate(network.output),
                format::rate(network.input)
            );
            let part = Part::Network(Arc::clone(&network.name));
            parts.push((part, network.name.to_string(), detail, colors.network));
        }
        for (part, name, detail, color) in parts {
            let open = self.part == part;
            let size = vec2(ui.available_width() - 10.0, 58.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, &name));
            if open || response.hovered() || response.has_focus() {
                ui.painter().rect_filled(rect, 4.0, colors.hover);
            }
            let chart = Rect::from_min_size(rect.min + vec2(9.0, 9.0), vec2(58.0, 40.0));
            monitor.with_history(|history| small(ui, chart, history, &part, color));
            chart::border(ui.painter(), chart, color);
            let text = Rect::from_min_max(pos2(chart.right() + 10.0, rect.top() + 8.0), rect.max);
            let mut inner = ui.new_child(eframe::egui::UiBuilder::new().max_rect(text));
            inner.spacing_mut().item_spacing.y = 1.0;
            inner.add(Label::new(RichText::new(name).size(14.5)).truncate());
            inner.add(Label::new(RichText::new(detail).small().weak()).truncate());
            if response.clicked() {
                self.part = part;
            }
        }
    }
}

/// The chart beside the name of a part.
fn small(ui: &Ui, rect: Rect, history: &History, part: &Part, color: Color32) {
    let painter = ui.painter_at(rect);
    fn line(values: &[f32], color: Color32, filled: bool) -> Line<'_> {
        Line {
            values,
            color,
            filled,
        }
    }
    let device = |tracks: &[DeviceTrack], name: &str| {
        let Some(track) = tracks.iter().find(|track| &*track.name == name) else {
            return;
        };
        if track.active.values().is_empty() {
            let lines = [
                line(track.input.values(), color, true),
                line(track.output.values(), color, false),
            ];
            chart::draw(&painter, rect, WINDOW, limit(track), &lines);
        } else {
            let lines = [line(track.active.values(), color, true)];
            chart::draw(&painter, rect, WINDOW, 100.0, &lines);
        }
    };
    match part {
        Part::Cpu => {
            let lines = [line(history.cpu.values(), color, true)];
            chart::draw(&painter, rect, WINDOW, 100.0, &lines);
        }
        Part::Memory => {
            let lines = [line(history.memory.values(), color, true)];
            chart::draw(&painter, rect, WINDOW, 100.0, &lines);
        }
        Part::Disk(name) => device(&history.disks, name),
        Part::Network(name) => device(&history.networks, name),
    }
}

/// The top of the axis for both directions of a device.
fn limit(track: &DeviceTrack) -> f32 {
    let newest = |values: &'_ [f32]| values.len().saturating_sub(WINDOW);
    let (input, output) = (track.input.values(), track.output.values());
    let shown = [&input[newest(input)..], &output[newest(output)..]];
    byte_limit(peak(&shown), SMALLEST_AXIS)
}

struct Page<'a> {
    snapshot: &'a Snapshot,
    monitor: &'a Monitor,
    /// How much time a chart shows.
    span: String,
}

impl Page<'_> {
    fn cpu(&self, ui: &mut Ui, cores: bool) {
        let info = self.monitor.info();
        head(ui, "CPU", &info.cpu_name);
        let color = palette(ui).cpu;
        ends(ui, "Utilization", "100%");
        if cores {
            self.cores(ui, color);
        } else {
            let rect = frame(ui, 260.0, color);
            self.monitor.with_history(|history| {
                let line = Line {
                    values: history.cpu.values(),
                    color,
                    filled: true,
                };
                chart::draw(&ui.painter_at(rect), rect, WINDOW, 100.0, &[line]);
            });
        }
        ends(ui, &self.span, "0");
        ui.add_space(12.0);
        let threads: u32 = self.snapshot.processes.iter().map(|one| one.threads).sum();
        let busiest = self.snapshot.cores.iter().copied().fold(0.0, f32::max);
        let mut facts = vec![
            ("Utilization", format::percent(self.snapshot.cpu)),
            ("Busiest processor", format::percent(busiest)),
            ("Processes", self.snapshot.processes.len().to_string()),
            ("Threads", threads.to_string()),
        ];
        let age = info
            .booted
            .and_then(|at| SystemTime::now().duration_since(at).ok());
        if let Some(age) = age {
            facts.push(("Up time", format::clock(age)));
        }
        let mut list = Vec::new();
        if let Some(mhz) = info.base_mhz.filter(|&mhz| mhz > 0) {
            list.push(("Base speed", format!("{:.2} GHz", mhz as f32 / 1000.0)));
        }
        if let Some(cores) = info.cores {
            list.push(("Cores", cores.to_string()));
        }
        list.push(("Logical processors", self.snapshot.cores.len().to_string()));
        list.push(("Instructions used", rtm_simd::Level::best().label().into()));
        bottom(ui, &facts, &list);
    }

    /// One chart for each logical CPU.
    fn cores(&self, ui: &mut Ui, color: Color32) {
        let count = self.snapshot.cores.len();
        let gap = 5.0;
        let width = ui.available_width();
        let columns = grid_columns(count);
        let lines = count.div_ceil(columns).max(1);
        let height = ((320.0 - gap * (lines - 1) as f32) / lines as f32).max(34.0);
        let size = vec2(
            (width - gap * (columns - 1) as f32) / columns as f32,
            height,
        );
        self.monitor.with_history(|history| {
            ui.spacing_mut().item_spacing.y = gap;
            for (line, cores) in self.snapshot.cores.chunks(columns).enumerate() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (column, &core) in cores.iter().enumerate() {
                        let index = line * columns + column;
                        let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
                        let painter = ui.painter_at(rect);
                        chart::grid(&painter, rect, palette(ui).grid);
                        if let Some(track) = history.cores.get(index) {
                            let line = Line {
                                values: track.values(),
                                color,
                                filled: true,
                            };
                            chart::draw(&painter, rect, WINDOW, 100.0, &[line]);
                        }
                        chart::border(&painter, rect, color);
                        response.on_hover_text(format!("CPU {index}: {}", format::percent(core)));
                    }
                });
            }
        });
    }

    fn memory(&self, ui: &mut Ui) {
        let memory = self.snapshot.memory;
        let total = format::bytes(memory.total);
        head(ui, "Memory", &total);
        let color = palette(ui).memory;
        ends(ui, "Memory in use", &total);
        let rect = frame(ui, 230.0, color);
        self.monitor.with_history(|history| {
            let line = Line {
                values: history.memory.values(),
                color,
                filled: true,
            };
            chart::draw(&ui.painter_at(rect), rect, WINDOW, 100.0, &[line]);
        });
        ends(ui, &self.span, "0");
        ui.add_space(10.0);

        ends(ui, "Composition", "");
        let available = memory.total.saturating_sub(memory.used);
        // Part of the cache can count as in use, depending on the system.
        let cached = memory.cached.min(available);
        let parts = [
            ("In use", memory.used, 0.35),
            ("Cached files", cached, 0.14),
            ("Free", available - cached, 0.0),
        ];
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::hover());
        let mut left = bar.left();
        for (name, bytes, strength) in parts {
            let share = bytes as f32 / memory.total.max(1) as f32;
            let right = left + bar.width() * share;
            let part = Rect::from_x_y_ranges(left..=right, bar.y_range());
            let stroke = Stroke::new(1.0, color.gamma_multiply(0.75));
            let fill = color.gamma_multiply(strength);
            ui.painter()
                .rect(part, 0.0, fill, stroke, StrokeKind::Inside);
            ui.interact(part, ui.scope_id().with(name), Sense::hover())
                .on_hover_text(format!("{name}: {}", format::bytes(bytes)));
            left = right;
        }
        ui.horizontal(|ui| {
            for (name, _, strength) in parts {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 10.0), Sense::hover());
                let fill = color.gamma_multiply(strength);
                ui.painter().rect_filled(rect, 0.0, fill);
                chart::border(ui.painter(), rect, color);
                ui.label(RichText::new(name).small());
                ui.add_space(6.0);
            }
        });
        ui.add_space(12.0);
        let mut facts = vec![
            ("In use", format::bytes(memory.used)),
            ("Available", format::bytes(available)),
            ("Cached", format::bytes(memory.cached)),
        ];
        if let Some((now, most)) = memory.committed {
            let value = format!("{} / {}", format::bytes(now), format::bytes(most));
            facts.push(("Committed", value));
        }
        if memory.swap_total > 0 {
            let used = format::bytes(memory.swap_used);
            let value = format!("{used} / {}", format::bytes(memory.swap_total));
            let name = if cfg!(windows) { "Page file" } else { "Swap" };
            facts.push((name, value));
        }
        bottom(ui, &facts, &[]);
    }

    fn disk(&self, ui: &mut Ui, name: &str) {
        let Some(disk) = self.snapshot.disks.iter().find(|one| &*one.name == name) else {
            return;
        };
        let color = palette(ui).disk;
        head(ui, &format!("Disk {name}"), "");
        if disk.active.is_some() {
            ends(ui, "Active time", "100%");
            let rect = frame(ui, 190.0, color);
            self.monitor.with_history(|history| {
                if let Some(track) = history.disks.iter().find(|one| &*one.name == name) {
                    let line = Line {
                        values: track.active.values(),
                        color,
                        filled: true,
                    };
                    chart::draw(&ui.painter_at(rect), rect, WINDOW, 100.0, &[line]);
                }
            });
            ends(ui, &self.span, "0");
            ui.add_space(8.0);
        }
        self.rates(ui, name, color, ["Read", "Write"], |history| &history.disks);
        let mut facts = vec![
            ("Read speed", format::rate(disk.input)),
            ("Write speed", format::rate(disk.output)),
        ];
        if let Some(active) = disk.active {
            facts.insert(0, ("Active time", format::percent(active)));
        }
        bottom(ui, &facts, &[]);
        ui.add_space(14.0);
        self.volumes(ui);
    }

    fn network(&self, ui: &mut Ui, name: &str) {
        let networks = &self.snapshot.networks;
        let Some(network) = networks.iter().find(|one| &*one.name == name) else {
            return;
        };
        let color = palette(ui).network;
        head(ui, name, "");
        self.rates(ui, name, color, ["Receive", "Send"], |history| {
            &history.networks
        });
        let facts = [
            ("Send", format::rate(network.output)),
            ("Receive", format::rate(network.input)),
        ];
        bottom(ui, &facts, &[]);
    }

    /// A chart with both directions of a device.
    fn rates(
        &self,
        ui: &mut Ui,
        name: &str,
        color: Color32,
        [input, output]: [&str; 2],
        tracks: impl Fn(&History) -> &[DeviceTrack],
    ) {
        let track = |history: &History| {
            let track = tracks(history).iter().position(|one| &*one.name == name)?;
            Some((track, limit(&tracks(history)[track])))
        };
        let Some((index, limit)) = self.monitor.with_history(track) else {
            return;
        };
        ends(ui, "Transfer rate", &format::rate(limit as u64));
        let rect = frame(ui, 190.0, color);
        let second = ui.visuals().text_color().gamma_multiply(0.8);
        self.monitor.with_history(|history| {
            let Some(track) = tracks(history).get(index) else {
                return;
            };
            let lines = [
                Line {
                    values: track.input.values(),
                    color,
                    filled: true,
                },
                Line {
                    values: track.output.values(),
                    color: second,
                    filled: false,
                },
            ];
            chart::draw(&ui.painter_at(rect), rect, WINDOW, limit, &lines);
        });
        ends(ui, &self.span, "0");
        ui.horizontal(|ui| {
            chart::key(ui, color, input);
            chart::key(ui, second, output);
        });
        ui.add_space(10.0);
    }

    fn volumes(&self, ui: &mut Ui) {
        let volumes = self.monitor.volumes();
        if volumes.is_empty() {
            return;
        }
        let colors = palette(ui);
        title(ui, "Space on all drives");
        for volume in volumes.iter() {
            let used = volume.total - volume.free;
            let share = percent(used, volume.total) / 100.0;
            ui.horizontal(|ui| {
                ui.label(&volume.mount);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(format!(
                        "{} free of {}",
                        format::bytes(volume.free),
                        format::bytes(volume.total)
                    ));
                });
            });
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
            ui.painter().rect_filled(bar, 2.5, colors.hover);
            let mut filled = bar;
            filled.set_width(bar.width() * share);
            let color = if share > 0.95 {
                colors.bad
            } else {
                colors.disk
            };
            ui.painter().rect_filled(filled, 2.5, color);
            ui.add_space(4.0);
        }
    }
}

/// A grid that is a bit wider than high, and full if possible: 4 by 3 for 12.
fn grid_columns(count: usize) -> usize {
    let ideal = (count as f32 * 1.4).sqrt();
    let away = |columns: usize| (columns as f32 - ideal).abs();
    (1..=count)
        .filter(|&columns| count.is_multiple_of(columns))
        .min_by(|&a, &b| away(a).total_cmp(&away(b)))
        .filter(|&columns| away(columns) < ideal * 0.5)
        .unwrap_or(ideal.round() as usize)
        .max(1)
}

/// The name of a part, and the name of its hardware at the right.
fn head(ui: &mut Ui, name: &str, hardware: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(27.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add(Label::new(RichText::new(hardware).size(15.0)).truncate());
        });
    });
    ui.add_space(2.0);
}

/// Small text at both ends of a line, above or below a chart.
fn ends(ui: &mut Ui, left: &str, right: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 13.0), Sense::hover());
    let font = FontId::proportional(12.0);
    let color = ui.visuals().weak_text_color();
    for (position, align, text) in [
        (rect.left_center(), Align2::LEFT_CENTER, left),
        (rect.right_center(), Align2::RIGHT_CENTER, right),
    ] {
        ui.painter()
            .text(position, align, text, font.clone(), color);
    }
}

fn frame(ui: &mut Ui, height: f32, color: Color32) -> Rect {
    let size = vec2(ui.available_width(), height);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    chart::grid(&ui.painter_at(rect), rect, palette(ui).grid);
    chart::border(ui.painter(), rect, color);
    rect
}

/// Large values at the left, and a list of small ones at the right.
fn bottom(ui: &mut Ui, facts: &[(&str, String)], list: &[(&str, String)]) {
    ui.horizontal_top(|ui| {
        let width = ui.available_width() - if list.is_empty() { 0.0 } else { 280.0 };
        ui.allocate_ui(vec2(width, 0.0), |ui| {
            ui.with_layout(
                Layout::left_to_right(Align::Min).with_main_wrap(true),
                |ui| {
                    ui.spacing_mut().item_spacing = vec2(30.0, 14.0);
                    for (name, value) in facts {
                        fact(ui, name, value, LARGE);
                    }
                },
            );
        });
        if !list.is_empty() {
            ui.add_space(20.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (name, value) in list {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(130.0, 17.0), Sense::hover());
                        let position = rect.left_center();
                        let color = ui.visuals().weak_text_color();
                        let font = FontId::proportional(12.5);
                        ui.painter()
                            .text(position, Align2::LEFT_CENTER, name, font, color);
                        ui.label(RichText::new(value).size(12.5));
                    });
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::grid_columns;

    #[test]
    fn grids_are_full_when_possible() {
        let columns = [0, 1, 2, 4, 6, 7, 8, 12, 16, 24, 32, 128].map(grid_columns);
        assert_eq!(columns, [1, 1, 2, 2, 3, 3, 4, 4, 4, 6, 8, 16]);
    }
}
