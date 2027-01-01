//! What the person can change, and what is kept until the next start.

use crate::widgets::{HEADER, card, title};
use egui::{ComboBox, Context, Id, ScrollArea, ThemePreference, Ui};
use rtm_source::{Settings, Source};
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

pub fn show(ui: &mut Ui, source: &dyn Source, about: &mut dyn FnMut(&mut Ui)) {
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
            let mut settings = source.settings();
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
            source.set(settings);
        });
        card(ui, |ui| {
            title(ui, "About");
            ui.label(format!("{} {}", crate::NAME, env!("CARGO_PKG_VERSION")));
            about(ui);
            if let Some(level) = source.instructions() {
                ui.weak(format!("Searches with {level} instructions on this CPU."));
            }
            if source.control().is_none() {
                ui.weak(crate::actions::READ_ONLY);
            }
        });
        ui.add_space(HEADER / 2.0);
    });
}

pub fn load(saved: &dyn Fn(&str) -> Option<String>, context: &Context, source: &dyn Source) {
    let theme = saved("theme").unwrap_or_default();
    if let Some((theme, ..)) = THEMES.iter().find(|(_, key, _)| *key == theme) {
        context.set_theme(*theme);
    }
    let millis = saved("interval").and_then(|text| text.parse::<u64>().ok());
    // Only the listed speeds, because a file can hold anything.
    if let Some(millis) = millis.filter(|wanted| INTERVALS.iter().any(|(one, _)| one == wanted)) {
        source.set(Settings {
            interval: Duration::from_millis(millis),
            ..source.settings()
        });
    }
}

pub fn save(keep: &mut dyn FnMut(&str, String), context: &Context, source: &dyn Source) {
    let theme = context.options(|options| options.theme_preference);
    if let Some((_, key, _)) = THEMES.iter().find(|(one, ..)| *one == theme) {
        keep("theme", (*key).to_owned());
    }
    let millis = source.settings().interval.as_millis();
    keep("interval", millis.to_string());
}
