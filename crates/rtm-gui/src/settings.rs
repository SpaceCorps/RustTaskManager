//! What the person can change, and what is kept until the next start.

use crate::widgets::{HEADER, card, title};
use eframe::{
    Storage,
    egui::{ComboBox, Id, ScrollArea, ThemePreference, Ui},
};
use rtm_engine::{Monitor, Settings};
use std::time::Duration;

const INTERVALS: [(u64, &str); 4] = [
    (500, "High (twice a second)"),
    (1000, "Normal (every second)"),
    (2000, "Low (every 2 seconds)"),
    (5000, "Very low (every 5 seconds)"),
];
const THEMES: [(ThemePreference, &str, &str); 3] = [
    (ThemePreference::System, "system", "Same as the system"),
    (ThemePreference::Light, "light", "Light"),
    (ThemePreference::Dark, "dark", "Dark"),
];

pub fn show(ui: &mut Ui, monitor: &Monitor) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(640.0_f32.min(ui.available_width() - 12.0));
        ui.add_space(4.0);
        card(ui, |ui| {
            title(ui, "App theme");
            for (theme, _, name) in THEMES {
                let mut now = ui.ctx().options(|options| options.theme_preference);
                if ui.radio_value(&mut now, theme, name).clicked() {
                    ui.ctx().set_theme(theme);
                }
            }
        });
        card(ui, |ui| {
            title(ui, "Update speed");
            let mut settings = monitor.settings();
            let name = INTERVALS
                .iter()
                .find(|(millis, _)| settings.interval == Duration::from_millis(*millis))
                .map_or("Custom", |(_, name)| name);
            ComboBox::from_id_salt(Id::unique("interval"))
                .selected_text(name)
                .width(240.0)
                .show_ui(ui, |ui| {
                    for (millis, name) in INTERVALS {
                        let interval = Duration::from_millis(millis);
                        ui.selectable_value(&mut settings.interval, interval, name);
                    }
                });
            ui.checkbox(&mut settings.paused, "Pause");
            monitor.set(settings);
        });
        card(ui, |ui| {
            title(ui, "About");
            ui.label(format!("{} {}", crate::NAME, env!("CARGO_PKG_VERSION")));
            let level = rtm_simd::Level::best().label();
            ui.weak(format!("Searches with {level} instructions on this CPU."));
        });
        ui.add_space(HEADER / 2.0);
    });
}

pub fn load(storage: &dyn Storage, context: &eframe::egui::Context, monitor: &Monitor) {
    let saved = storage.get_string("theme").unwrap_or_default();
    if let Some((theme, ..)) = THEMES.iter().find(|(_, key, _)| *key == saved) {
        context.set_theme(*theme);
    }
    let saved = storage.get_string("interval");
    let millis = saved.and_then(|text| text.parse::<u64>().ok());
    // Only the listed speeds, because a file can hold anything.
    if let Some(millis) = millis.filter(|wanted| INTERVALS.iter().any(|(one, _)| one == wanted)) {
        monitor.set(Settings {
            interval: Duration::from_millis(millis),
            ..monitor.settings()
        });
    }
}

pub fn save(storage: &mut dyn Storage, context: &eframe::egui::Context, monitor: &Monitor) {
    let theme = context.options(|options| options.theme_preference);
    if let Some((_, key, _)) = THEMES.iter().find(|(one, ..)| *one == theme) {
        storage.set_string("theme", (*key).to_owned());
    }
    let millis = monitor.settings().interval.as_millis();
    storage.set_string("interval", millis.to_string());
}
