//! Colors and text sizes.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, Theme, Ui, Visuals};

/// Each resource keeps its color on every page.
pub struct Palette {
    pub cpu: Color32,
    pub memory: Color32,
    pub disk: Color32,
    pub network: Color32,
    pub good: Color32,
    pub bad: Color32,
    /// The background of a chart.
    pub well: Color32,
    pub grid: Color32,
}

const DARK: Palette = Palette {
    cpu: Color32::from_rgb(0xf0, 0xb0, 0x4c),
    memory: Color32::from_rgb(0x6c, 0xb0, 0xf2),
    disk: Color32::from_rgb(0x79, 0xc9, 0x8b),
    network: Color32::from_rgb(0xd0, 0x94, 0xe0),
    good: Color32::from_rgb(0x79, 0xc9, 0x8b),
    bad: Color32::from_rgb(0xf0, 0x80, 0x76),
    well: Color32::from_rgb(0x16, 0x1b, 0x20),
    grid: Color32::from_rgb(0x2b, 0x33, 0x3b),
};

const LIGHT: Palette = Palette {
    cpu: Color32::from_rgb(0xa8, 0x66, 0x00),
    memory: Color32::from_rgb(0x1c, 0x66, 0xb0),
    disk: Color32::from_rgb(0x1f, 0x7a, 0x3c),
    network: Color32::from_rgb(0x8a, 0x3a, 0xa6),
    good: Color32::from_rgb(0x1f, 0x7a, 0x3c),
    bad: Color32::from_rgb(0xb8, 0x32, 0x28),
    well: Color32::from_rgb(0xff, 0xff, 0xff),
    grid: Color32::from_rgb(0xdd, 0xe2, 0xe7),
};

pub fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn install(context: &egui::Context) {
    context.set_visuals_of(Theme::Dark, dark());
    context.set_visuals_of(Theme::Light, light());
    context.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(14.0)),
            (TextStyle::Button, FontId::proportional(14.0)),
            (TextStyle::Heading, FontId::proportional(20.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 4.0);
        // Text in the lists is there to click on, not to select.
        style.interaction.selectable_labels = false;
    });
}

fn dark() -> Visuals {
    let mut visuals = Visuals::dark();
    let text = Color32::from_rgb(0xe3, 0xe8, 0xec);
    visuals.panel_fill = Color32::from_rgb(0x1f, 0x26, 0x2d);
    visuals.window_fill = Color32::from_rgb(0x28, 0x30, 0x38);
    visuals.extreme_bg_color = DARK.well;
    visuals.faint_bg_color = Color32::from_rgb(0x23, 0x2b, 0x32);
    visuals.weak_text_color = Some(Color32::from_rgb(0x9a, 0xa6, 0xb0));
    visuals.selection.bg_fill = Color32::from_rgb(0x2f, 0x4d, 0x68);
    visuals.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, DARK.grid);
    shape(
        &mut visuals,
        text,
        [
            Color32::from_rgb(0x30, 0x3a, 0x43),
            Color32::from_rgb(0x2a, 0x33, 0x3b),
        ],
    );
    visuals
}

fn light() -> Visuals {
    let mut visuals = Visuals::light();
    let text = Color32::from_rgb(0x1d, 0x24, 0x2a);
    visuals.panel_fill = Color32::from_rgb(0xf1, 0xf4, 0xf6);
    visuals.window_fill = Color32::WHITE;
    visuals.extreme_bg_color = LIGHT.well;
    visuals.faint_bg_color = Color32::from_rgb(0xe9, 0xed, 0xf0);
    visuals.weak_text_color = Some(Color32::from_rgb(0x55, 0x61, 0x6b));
    visuals.selection.bg_fill = Color32::from_rgb(0xc4, 0xdd, 0xf3);
    visuals.selection.stroke = Stroke::new(1.0, text);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LIGHT.grid);
    shape(
        &mut visuals,
        text,
        [
            Color32::from_rgb(0xdd, 0xe3, 0xe8),
            Color32::from_rgb(0xe2, 0xe8, 0xed),
        ],
    );
    visuals
}

fn shape(visuals: &mut Visuals, text: Color32, [button, hovered]: [Color32; 2]) {
    let widgets = &mut visuals.widgets;
    widgets.inactive.weak_bg_fill = button;
    // Rows of a list use this too, so it is weaker than a button.
    widgets.hovered.bg_fill = hovered;
    widgets.hovered.weak_bg_fill = hovered;
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = CornerRadius::same(5);
        state.fg_stroke.color = text;
        state.expansion = 0.0;
    }
}
