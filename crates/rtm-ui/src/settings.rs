//! What the person can change, and what is kept until the next start.

use crate::theme::Appearance;
use crate::widgets::{HEADER, card, title};
use egui::{ComboBox, Id, ScrollArea, Ui};
use rtm_source::{Settings, Source};
use std::time::Duration;

const INTERVALS: [(u64, &str); 4] = [
    (500, "High (twice a second)"),
    (1000, "Normal (every second)"),
    (2000, "Low (every 2 seconds)"),
    (5000, "Very low (every 5 seconds)"),
];

pub fn show(
    ui: &mut Ui,
    appearance: &mut Appearance,
    source: &dyn Source,
    about: &mut dyn FnMut(&mut Ui),
) {
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.set_max_width(820.0_f32.min(ui.available_width() - 12.0));
        ui.add_space(4.0);
        card(ui, |ui| appearance.show(ui));
        card(ui, |ui| {
            title(ui, "Update speed");
            let mut settings = source.settings();
            let name = INTERVALS
                .iter()
                .find(|(millis, _)| settings.interval == Duration::from_millis(*millis))
                .map_or("Custom", |(_, name)| name);
            ComboBox::from_id_salt(Id::unique("interval"))
                .selected_text(name)
                .width(240.0_f32.min(ui.available_width()))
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

pub fn load(saved: &dyn Fn(&str) -> Option<String>, source: &dyn Source) {
    let millis = saved("interval").and_then(|text| text.parse::<u64>().ok());
    // Only the listed speeds, because a file can hold anything.
    if let Some(millis) = millis.filter(|wanted| INTERVALS.iter().any(|(one, _)| one == wanted)) {
        source.set(Settings {
            interval: Duration::from_millis(millis),
            ..source.settings()
        });
    }
}

pub fn save(keep: &mut dyn FnMut(&str, String), source: &dyn Source) {
    let millis = source.settings().interval.as_millis();
    keep("interval", millis.to_string());
}
