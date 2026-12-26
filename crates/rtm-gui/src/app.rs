use crate::{
    actions::Actions, performance, ports::Ports, processes::Processes, theme::palette,
    timeline::Timeline,
};
use eframe::egui::{self, Align, CentralPanel, Key, Layout, Modifiers, Panel, RichText, Ui};
use rtm_engine::{Monitor, Settings};
use rtm_model::{Snapshot, total};
use rtm_view::format;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Processes,
    Performance,
    Ports,
}

const INTERVALS: [(u64, &str); 4] = [
    (500, "Twice a second"),
    (1000, "Every second"),
    (2000, "Every 2 seconds"),
    (5000, "Every 5 seconds"),
];

pub struct App {
    monitor: Monitor,
    hidden: Arc<AtomicBool>,
    page: Page,
    timeline: Timeline,
    processes: Processes,
    ports: Ports,
    actions: Actions,
}

impl App {
    pub fn new(monitor: Monitor, hidden: Arc<AtomicBool>) -> Self {
        Self {
            monitor,
            hidden,
            page: Page::Processes,
            timeline: Timeline::default(),
            processes: Processes::default(),
            ports: Ports::default(),
            actions: Actions::default(),
        }
    }

    fn keys(&mut self, ui: &Ui) {
        let command = Modifiers::COMMAND;
        for (key, page) in [
            (Key::Num1, Page::Processes),
            (Key::Num2, Page::Performance),
            (Key::Num3, Page::Ports),
        ] {
            if ui.input_mut(|input| input.consume_key(command, key)) {
                self.page = page;
            }
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (page, name) in [
                (Page::Processes, "Processes"),
                (Page::Performance, "Performance"),
                (Page::Ports, "Ports"),
            ] {
                ui.selectable_value(&mut self.page, page, name);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut settings = self.monitor.settings();
                let label = INTERVALS
                    .iter()
                    .find(|(millis, _)| settings.interval == Duration::from_millis(*millis))
                    .map_or("Update speed", |(_, name)| name);
                ui.menu_button("Theme", |ui| {
                    let mut theme = ui.ctx().options(|options| options.theme_preference);
                    for (value, name) in [
                        (egui::ThemePreference::System, "Same as system"),
                        (egui::ThemePreference::Light, "Light"),
                        (egui::ThemePreference::Dark, "Dark"),
                    ] {
                        if ui.selectable_value(&mut theme, value, name).clicked() {
                            ui.ctx().set_theme(theme);
                        }
                    }
                });
                ui.menu_button(label, |ui| {
                    for (millis, name) in INTERVALS {
                        let interval = Duration::from_millis(millis);
                        ui.selectable_value(&mut settings.interval, interval, name);
                    }
                });
                let pause = if settings.paused { "Resume" } else { "Pause" };
                if ui.button(pause).clicked() {
                    settings.paused = !settings.paused;
                }
                // Listing sockets is slow, so it only runs while they are shown.
                self.monitor.set(Settings {
                    sockets: self.page == Page::Ports,
                    ..settings
                });
                if settings.paused {
                    ui.label(RichText::new("Paused").color(palette(ui).cpu));
                }
                if let Some(error) = self.monitor.error() {
                    ui.colored_label(palette(ui).bad, format!("Can't read the system: {error}"));
                }
            });
        });
    }
}

/// CPU, memory, disk and network in one line of large numbers.
fn readouts(ui: &mut Ui, snapshot: &Snapshot) {
    let palette = palette(ui);
    let memory = snapshot.memory;
    let (read, write) = total(&snapshot.disks);
    let (received, sent) = total(&snapshot.networks);
    let items = [
        (
            palette.cpu,
            "CPU",
            format::percent(snapshot.cpu),
            format!("{} logical CPUs", snapshot.cores.len()),
        ),
        (
            palette.memory,
            "Memory",
            format::bytes(memory.used),
            format!("of {}", format::bytes(memory.total)),
        ),
        (
            palette.disk,
            "Disk",
            format::rate(read + write),
            format!("{} read, {} write", format::rate(read), format::rate(write)),
        ),
        (
            palette.network,
            "Network",
            format::rate(received + sent),
            format!("{} in, {} out", format::rate(received), format::rate(sent)),
        ),
    ];
    ui.columns(items.len(), |columns| {
        for (ui, (color, name, value, detail)) in columns.iter_mut().zip(items) {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(name).small().color(color));
            ui.label(RichText::new(value).size(24.0));
            ui.add(egui::Label::new(RichText::new(detail).small().weak()).truncate());
        }
    });
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let minimized = ui.input(|input| input.viewport().minimized == Some(true));
        self.hidden.store(minimized, Ordering::Relaxed);
        let Some(snapshot) = self.monitor.snapshot() else {
            CentralPanel::default().show(ui, |ui| match self.monitor.error() {
                Some(error) => ui.label(format!("Can't read the system: {error}")),
                None => ui.weak("Reading the system…"),
            });
            return;
        };
        if !self.actions.is_open() {
            self.keys(ui);
        }
        Panel::top("top").resizable(false).show(ui, |ui| {
            ui.add_space(4.0);
            self.top_bar(ui);
            ui.add_space(2.0);
            readouts(ui, &snapshot);
            ui.add_space(4.0);
            self.timeline.show(ui, &self.monitor);
            ui.add_space(4.0);
        });
        match self.page {
            Page::Processes => {
                self.processes.show(
                    ui,
                    &snapshot,
                    &mut self.timeline,
                    &self.monitor,
                    &mut self.actions,
                );
            }
            Page::Performance => {
                performance::show(ui, &snapshot, &self.monitor, self.timeline.window());
            }
            Page::Ports => {
                if let Some(key) = self.ports.show(ui, &snapshot, &self.monitor) {
                    self.processes.select(key);
                    self.page = Page::Processes;
                }
            }
        }
        self.actions.confirm(ui, &snapshot, &self.monitor);
    }
}
