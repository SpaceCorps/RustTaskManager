//! A page for every part of the computer, with a small chart of each at the left.

use crate::{
    chart::{self, Line},
    theme::palette,
    widgets::{fact, narrow, title},
};
use egui::{
    Align, Align2, Color32, FontId, FontSelection, Label, Layout, Panel, Rect, RichText, Role,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetText, pos2, vec2,
};
use rtm_history::{DeviceTrack, GpuTrack, History, Track};
use rtm_model::{Device, Snapshot, percent};
use rtm_source::{Os, Source};
use rtm_view::{
    chart::{byte_limit, grid_columns, peak},
    format,
};
use std::sync::Arc;

/// Samples in a chart.
const WINDOW: usize = 60;
/// Quiet devices should look quiet, so the axis never gets smaller than this.
const SMALLEST_AXIS: f32 = 128.0 * 1024.0;
const LARGE: f32 = 20.0;
/// The width of the names in the list of small values.
const LIST_NAME: f32 = 130.0;

#[derive(Clone, Default, PartialEq)]
enum Part {
    #[default]
    Cpu,
    Memory,
    Disk(Arc<str>),
    Network(Arc<str>),
    Gpu(Arc<str>),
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

    pub fn show(&mut self, ui: &mut Ui, snapshot: &Snapshot, source: &dyn Source) {
        let gone = |devices: &[Device], name| devices.iter().all(|device| device.name != name);
        match &self.part {
            Part::Disk(name) if gone(&snapshot.disks, name.clone()) => self.part = Part::Cpu,
            Part::Network(name) if gone(&snapshot.networks, name.clone()) => self.part = Part::Cpu,
            Part::Gpu(id) if snapshot.gpus.iter().all(|gpu| gpu.id != *id) => {
                self.part = Part::Cpu;
            }
            _ => {}
        }
        // Where the list would leave no room for the page, it goes above it.
        let narrow = narrow(ui);
        let above = narrow && ui.available_width() < 520.0;
        if !above {
            Panel::left("parts")
                .resizable(false)
                .show_separator_line(false)
                .exact_size(if narrow { 200.0 } else { 236.0 })
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        self.parts(ui, snapshot, source, 1);
                    });
                });
        }
        ScrollArea::vertical()
            .id_salt("part")
            .auto_shrink(false)
            .show(ui, |ui| {
                // Leaves room for the scroll bar.
                ui.set_width(ui.available_width() - 14.0);
                if above {
                    let columns = (ui.available_width() / 170.0).max(2.0) as usize;
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing = vec2(4.0, 2.0);
                        self.parts(ui, snapshot, source, columns);
                    });
                    ui.add_space(10.0);
                }
                let seconds = source.settings().interval.as_secs_f32() * WINDOW as f32;
                let page = Page {
                    snapshot,
                    source,
                    span: format!("{seconds:.0} seconds"),
                };
                match self.part.clone() {
                    Part::Cpu => page.cpu(ui, self.cores),
                    Part::Memory => page.memory(ui),
                    Part::Disk(name) => page.disk(ui, &name),
                    Part::Network(name) => page.network(ui, &name),
                    Part::Gpu(id) => page.gpu(ui, &id),
                }
                ui.add_space(16.0);
            });
    }

    fn parts(&mut self, ui: &mut Ui, snapshot: &Snapshot, source: &dyn Source, columns: usize) {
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
        for (index, gpu) in snapshot.gpus.iter().enumerate() {
            let mut detail: Vec<String> = gpu.busy.map(format::percent).into_iter().collect();
            detail.extend(gpu.temperature.map(format::celsius));
            if detail.is_empty() {
                detail.push(gpu.name.to_string());
            }
            let part = Part::Gpu(Arc::clone(&gpu.id));
            let name = format!("GPU {index}");
            parts.push((part, name, detail.join("  "), colors.gpu));
        }
        let gap = ui.spacing().item_spacing.x;
        let width = if columns == 1 {
            ui.available_width() - 10.0
        } else {
            (ui.available_width() - gap * (columns - 1) as f32) / columns as f32
        };
        // A narrow card has a smaller chart, and wraps its values.
        let narrow = narrow(ui);
        let picture = if narrow {
            vec2(40.0, 40.0)
        } else {
            vec2(58.0, 40.0)
        };
        for line in parts.chunks(columns) {
            let mut draw = |ui: &mut Ui| {
                for (part, name, detail, color) in line {
                    let open = self.part == *part;
                    let size = vec2(width, 58.0);
                    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
                    response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, name));
                    if open || response.hovered() || response.has_focus() {
                        ui.painter().rect_filled(rect, colors.control, colors.hover);
                    }
                    let chart = Rect::from_min_size(rect.min + vec2(9.0, 9.0), picture);
                    source.with_history(|history| small(ui, chart, history, part, *color));
                    chart::border(ui.painter(), chart, *color);
                    let top = if narrow { 3.0 } else { 8.0 };
                    let left = chart.right() + if narrow { 7.0 } else { 10.0 };
                    let text = Rect::from_min_max(pos2(left, rect.top() + top), rect.max);
                    // In a row of cards, the name stays above the values.
                    let column = egui::UiBuilder::new()
                        .max_rect(text)
                        .layout(Layout::top_down(Align::Min));
                    let mut inner = ui.new_child(column);
                    inner.spacing_mut().item_spacing.y = 1.0;
                    let size = if narrow { 13.0 } else { 14.5 };
                    inner.add(Label::new(RichText::new(name).size(size)).truncate());
                    let detail = RichText::new(detail).small().weak();
                    inner.add(if narrow {
                        // Two lines are what a card has room for.
                        let style = inner.style();
                        let text = WidgetText::from(detail);
                        let mut text = Arc::unwrap_or_clone(text.into_layout_job(
                            style,
                            FontSelection::Default,
                            Align::Min,
                        ));
                        text.wrap.max_rows = 2;
                        Label::new(text).wrap()
                    } else {
                        Label::new(detail).truncate()
                    });
                    if response.clicked() {
                        self.part = part.clone();
                    }
                }
            };
            if columns == 1 {
                draw(ui);
            } else {
                ui.horizontal(draw);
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
        Part::Gpu(id) => {
            if let Some(track) = history.gpus.iter().find(|track| track.id == *id) {
                // A GPU that does not tell how busy it is shows its memory.
                let busy = track.busy.values();
                let values = if busy.is_empty() {
                    track.memory.values()
                } else {
                    busy
                };
                let lines = [line(values, color, true)];
                chart::draw(&painter, rect, WINDOW, 100.0, &lines);
            }
        }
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
    source: &'a dyn Source,
    /// How much time a chart shows.
    span: String,
}

impl Page<'_> {
    fn cpu(&self, ui: &mut Ui, cores: bool) {
        let info = self.source.info();
        head(ui, "CPU", &info.cpu_name);
        let color = palette(ui).cpu;
        ends(ui, "Utilization", "100%");
        if cores {
            self.cores(ui, color);
        } else {
            let rect = frame(ui, 260.0, color);
            self.source.with_history(|history| {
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
            .and_then(|at| self.source.now().duration_since(at).ok());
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
        if let Some(level) = self.source.instructions() {
            list.push(("Instructions used", level.into()));
        }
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
        self.source.with_history(|history| {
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
        self.source.with_history(|history| {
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
            let name = if self.source.os() == Os::Windows {
                "Page file"
            } else {
                "Swap"
            };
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
            self.source.with_history(|history| {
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

    fn gpu(&self, ui: &mut Ui, id: &str) {
        let gpus = &self.snapshot.gpus;
        let Some((index, gpu)) = gpus.iter().enumerate().find(|(_, gpu)| &*gpu.id == id) else {
            return;
        };
        let color = palette(ui).gpu;
        head(ui, &format!("GPU {index}"), &gpu.name);
        if gpu.busy.is_some() {
            ends(ui, "Utilization", "100%");
            self.gpu_chart(ui, id, color, |track| &track.busy);
            ends(ui, &self.span, "0");
            ui.add_space(8.0);
        }
        if let Some((_, total)) = gpu.vram_used.zip(gpu.vram_total) {
            ends(ui, "Dedicated memory", &format::bytes(total));
            self.gpu_chart(ui, id, color, |track| &track.memory);
            ends(ui, &self.span, "0");
            ui.add_space(8.0);
        }
        let memory = |used: Option<u64>, total: Option<u64>| match (used, total) {
            (Some(used), Some(total)) => Some(format!(
                "{} / {}",
                format::bytes(used),
                format::bytes(total)
            )),
            (used, total) => used.or(total).map(format::bytes),
        };
        // What the GPU does not tell is left out.
        let facts: Vec<(&str, String)> = [
            ("Utilization", gpu.busy.map(format::percent)),
            ("Dedicated memory", memory(gpu.vram_used, gpu.vram_total)),
            ("Shared memory", memory(gpu.shared_used, gpu.shared_total)),
            ("Temperature", gpu.temperature.map(format::celsius)),
            ("Power", gpu.power.map(format::watts)),
            ("Clock", gpu.clock_mhz.map(|mhz| format!("{mhz} MHz"))),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
        let link = match (&gpu.link_speed, gpu.link_width) {
            (Some(speed), Some(width)) => Some(format!("{speed} x{width}")),
            (speed, width) => speed.clone().or(width.map(|width| format!("x{width}"))),
        };
        let list: Vec<(&str, String)> = [
            ("Driver", gpu.driver.clone()),
            ("Driver version", gpu.driver_version.clone()),
            ("Bus address", gpu.bus.clone()),
            ("PCIe link", link),
            ("VBIOS", gpu.vbios.clone()),
        ]
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)))
        .collect();
        if facts.is_empty() && list.is_empty() {
            ui.weak("This GPU reports no readings.");
        }
        bottom(ui, &facts, &list);
    }

    fn gpu_chart(&self, ui: &mut Ui, id: &str, color: Color32, pick: fn(&GpuTrack) -> &Track) {
        let rect = frame(ui, 150.0, color);
        self.source.with_history(|history| {
            if let Some(track) = history.gpus.iter().find(|track| &*track.id == id) {
                let line = Line {
                    values: pick(track).values(),
                    color,
                    filled: true,
                };
                chart::draw(&ui.painter_at(rect), rect, WINDOW, 100.0, &[line]);
            }
        });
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
        let Some((index, limit)) = self.source.with_history(track) else {
            return;
        };
        ends(ui, "Transfer rate", &format::rate(limit as u64));
        let rect = frame(ui, 190.0, color);
        let second = ui.visuals().text_color().gamma_multiply(0.8);
        self.source.with_history(|history| {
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
        let volumes = self.source.volumes();
        if volumes.is_empty() {
            return;
        }
        let colors = palette(ui);
        title(ui, "Space on all drives");
        for volume in volumes.iter() {
            let used = volume.total - volume.free;
            let share = percent(used, volume.total) / 100.0;
            ui.horizontal(|ui| {
                if !narrow(ui) {
                    ui.label(&volume.mount);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.weak(format!(
                        "{} free of {}",
                        format::bytes(volume.free),
                        format::bytes(volume.total)
                    ));
                    // A long path gives way to the sizes.
                    if narrow(ui) {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.add(Label::new(&*volume.mount).truncate());
                        });
                    }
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

/// The name of a part, and the name of its hardware at the right.
fn head(ui: &mut Ui, name: &str, hardware: &str) {
    let hardware = Label::new(RichText::new(hardware).size(15.0));
    let name = RichText::new(name).size(27.0);
    if narrow(ui) && ui.available_width() < 500.0 {
        // The whole name of the hardware, below the name of the part.
        ui.label(name);
        ui.add(hardware.wrap());
    } else {
        ui.horizontal(|ui| {
            ui.label(name);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(hardware.truncate());
            });
        });
    }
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

/// Large values at the left, and a list of small ones at the right, or below
/// them where there is no room for both.
fn bottom(ui: &mut Ui, facts: &[(&str, String)], list: &[(&str, String)]) {
    let widest = list
        .iter()
        .map(|(_, value)| {
            let font = FontId::proportional(12.5);
            let color = ui.visuals().text_color();
            ui.painter()
                .layout_no_wrap(value.clone(), font, color)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let gap = ui.spacing().item_spacing.x;
    let left = ui.available_width() - (LIST_NAME + gap + widest) - 20.0 - 2.0 * gap;
    if list.is_empty() {
        large_values(ui, facts);
    } else if left >= 300.0 {
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(left, 0.0), |ui| large_values(ui, facts));
            ui.add_space(20.0);
            small_values(ui, list);
        });
    } else {
        large_values(ui, facts);
        ui.add_space(14.0);
        small_values(ui, list);
    }
}

fn large_values(ui: &mut Ui, facts: &[(&str, String)]) {
    ui.with_layout(
        Layout::left_to_right(Align::Min).with_main_wrap(true),
        |ui| {
            ui.spacing_mut().item_spacing = vec2(30.0, 14.0);
            for (name, value) in facts {
                fact(ui, name, value, LARGE);
            }
        },
    );
}

fn small_values(ui: &mut Ui, list: &[(&str, String)]) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        for (name, value) in list {
            ui.horizontal(|ui| {
                let width = if narrow(ui) { 110.0 } else { LIST_NAME };
                let (rect, _) = ui.allocate_exact_size(vec2(width, 17.0), Sense::hover());
                let position = rect.left_center();
                let color = ui.visuals().weak_text_color();
                let font = FontId::proportional(12.5);
                ui.painter()
                    .text(position, Align2::LEFT_CENTER, name, font, color);
                ui.add(Label::new(RichText::new(value).size(12.5)).truncate());
            });
        }
    });
}
