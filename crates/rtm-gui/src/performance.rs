//! Charts for every part of the computer.

use crate::{
    chart::{self, Line},
    theme::palette,
};
use eframe::egui::{
    Align, CentralPanel, Color32, Layout, Rect, RichText, ScrollArea, Sense, Ui, vec2,
};
use rtm_engine::Monitor;
use rtm_model::{Device, Snapshot, percent};
use rtm_view::{
    chart::{byte_limit, peak},
    format,
};

const TALL: f32 = 120.0;
/// Quiet devices should look quiet, so the axis never gets smaller than this.
const SMALLEST_AXIS: f32 = 128.0 * 1024.0;
const CORE_WINDOW: usize = 60;

pub fn show(ui: &mut Ui, snapshot: &Snapshot, monitor: &Monitor, window: usize) {
    CentralPanel::default().show(ui, |ui| {
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Leaves room for the scroll bar.
            ui.set_width(ui.available_width() - 6.0);
            cores(ui, snapshot, monitor);
            ui.add_space(12.0);
            memory(ui, snapshot, monitor, window);
            ui.add_space(12.0);
            let colors = palette(ui);
            let (disk, network) = (colors.disk, colors.network);
            devices(
                ui,
                ("Disk", disk),
                (&snapshot.disks, "read", "write"),
                |draw| {
                    monitor.with_history(|history| {
                        draw(history.disk_read.values(), history.disk_write.values());
                    });
                },
                window,
            );
            ui.add_space(12.0);
            devices(
                ui,
                ("Network", network),
                (&snapshot.networks, "in", "out"),
                |draw| {
                    monitor.with_history(|history| {
                        draw(history.net_in.values(), history.net_out.values());
                    });
                },
                window,
            );
            ui.add_space(12.0);
            volumes(ui, monitor);
        });
    });
}

fn title(ui: &mut Ui, name: &str, color: Color32, detail: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(name).size(17.0).color(color));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(detail);
        });
    });
}

fn frame(ui: &mut Ui, size: eframe::egui::Vec2) -> Rect {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let colors = palette(ui);
    ui.painter().rect_filled(rect, 5.0, colors.well);
    rect
}

/// One small chart for each logical CPU.
fn cores(ui: &mut Ui, snapshot: &Snapshot, monitor: &Monitor) {
    let color = palette(ui).cpu;
    let count = snapshot.cores.len();
    let busiest = snapshot.cores.iter().copied().fold(0.0, f32::max);
    title(
        ui,
        "CPU",
        color,
        &format!(
            "{} of {count} logical CPUs, busiest one at {}",
            format::percent(snapshot.cpu),
            format::percent(busiest)
        ),
    );
    let gap = 6.0;
    // Wide charts for a few CPUs, and small ones for many.
    let wanted: f32 = if count <= 16 { 150.0 } else { 84.0 };
    let width = ui.available_width();
    let columns = (((width + gap) / (wanted + gap)) as usize).clamp(1, count.max(1));
    let size = vec2(
        (width - gap * (columns - 1) as f32) / columns as f32,
        if count <= 16 { 64.0 } else { 44.0 },
    );
    monitor.with_history(|history| {
        for (line, cores) in snapshot.cores.chunks(columns).enumerate() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (column, &core) in cores.iter().enumerate() {
                    let index = line * columns + column;
                    let rect = frame(ui, size);
                    if let Some(track) = history.cores.get(index) {
                        let line = Line {
                            values: track.values(),
                            color,
                            filled: true,
                        };
                        let painter = ui.painter_at(rect);
                        chart::draw(&painter, rect, CORE_WINDOW, 100.0, &[line]);
                    }
                    ui.painter().text(
                        rect.left_top() + vec2(6.0, 4.0),
                        eframe::egui::Align2::LEFT_TOP,
                        format!("{index}   {}", format::percent(core)),
                        eframe::egui::FontId::proportional(11.0),
                        ui.visuals().weak_text_color(),
                    );
                }
            });
        }
    });
}

fn memory(ui: &mut Ui, snapshot: &Snapshot, monitor: &Monitor, window: usize) {
    let color = palette(ui).memory;
    let memory = snapshot.memory;
    let swap = if memory.swap_total == 0 {
        "no swap".to_owned()
    } else {
        format!(
            "swap {} of {}",
            format::bytes(memory.swap_used),
            format::bytes(memory.swap_total)
        )
    };
    title(
        ui,
        "Memory",
        color,
        &format!(
            "{} of {}, {swap}",
            format::bytes(memory.used),
            format::bytes(memory.total)
        ),
    );
    let rect = frame(ui, vec2(ui.available_width(), TALL));
    let painter = ui.painter_at(rect);
    chart::grid(&painter, rect, palette(ui).grid);
    monitor.with_history(|history| {
        let line = Line {
            values: history.memory.values(),
            color,
            filled: true,
        };
        chart::draw(&painter, rect, window, 100.0, &[line]);
    });
}

/// `read` calls its argument with the two tracks, while it holds the history.
fn devices(
    ui: &mut Ui,
    (name, color): (&str, Color32),
    (devices, input, output): (&[Device], &str, &str),
    read: impl FnOnce(&mut dyn FnMut(&[f32], &[f32])),
    window: usize,
) {
    let (all_in, all_out) = rtm_model::total(devices);
    title(
        ui,
        name,
        color,
        &format!(
            "{} {input}, {} {output}",
            format::rate(all_in),
            format::rate(all_out)
        ),
    );
    if devices.is_empty() {
        ui.weak("The system does not report any.");
        return;
    }
    let rect = frame(ui, vec2(ui.available_width(), TALL));
    let painter = ui.painter_at(rect);
    chart::grid(&painter, rect, palette(ui).grid);
    let second = ui.visuals().text_color().gamma_multiply(0.75);
    let mut limit = SMALLEST_AXIS;
    read(&mut |inputs, outputs| {
        let visible = |values: &[f32]| values.len().saturating_sub(window);
        let shown = [&inputs[visible(inputs)..], &outputs[visible(outputs)..]];
        limit = byte_limit(peak(&shown), SMALLEST_AXIS);
        let lines = [
            Line {
                values: inputs,
                color,
                filled: true,
            },
            Line {
                values: outputs,
                color: second,
                filled: false,
            },
        ];
        chart::draw(&painter, rect, window, limit, &lines);
    });
    painter.text(
        rect.left_top() + vec2(8.0, 5.0),
        eframe::egui::Align2::LEFT_TOP,
        format!("{} at the top", format::rate(limit as u64)),
        eframe::egui::FontId::proportional(11.0),
        ui.visuals().weak_text_color(),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(input).small().color(color));
        ui.label(RichText::new(output).small().color(second));
        if devices.len() > 1 {
            // Only the busy ones, because some computers have dozens.
            for device in devices.iter().filter(|one| one.input + one.output > 0) {
                ui.label(
                    RichText::new(format!(
                        "{}: {} {input}, {} {output}",
                        device.name,
                        format::rate(device.input),
                        format::rate(device.output)
                    ))
                    .small()
                    .weak(),
                );
            }
        } else {
            ui.label(RichText::new(&*devices[0].name).small().weak());
        }
    });
}

fn volumes(ui: &mut Ui, monitor: &Monitor) {
    let volumes = monitor.volumes();
    if volumes.is_empty() {
        return;
    }
    let colors = palette(ui);
    title(ui, "Space", colors.disk, "");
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
        let bar = frame(ui, vec2(ui.available_width(), 6.0));
        let mut filled = bar;
        filled.set_width(bar.width() * share);
        let color = if share > 0.95 {
            colors.bad
        } else {
            colors.disk
        };
        ui.painter().rect_filled(filled, 3.0, color);
        ui.add_space(4.0);
    }
}
