//! Colors and text sizes, after the Task Manager of Windows 11.

use egui::{
    self, Color32, CornerRadius, FontId, Rgba, Stroke, TextStyle, Theme, Ui, Visuals, lerp,
};

/// Each resource keeps its color on every page.
pub struct Palette {
    /// The frame around the pages.
    pub frame: Color32,
    /// The background of the pages.
    pub page: Color32,
    /// The lines between columns and parts of a page.
    pub line: Color32,
    /// Behind a button under the pointer, and behind the open page.
    pub hover: Color32,
    pub field: Color32,
    pub accent: Color32,
    pub cpu: Color32,
    pub memory: Color32,
    pub disk: Color32,
    pub network: Color32,
    pub gpu: Color32,
    pub good: Color32,
    pub bad: Color32,
    /// The grid of a chart.
    pub grid: Color32,
    /// Behind numbers, from idle to busy.
    heat: [Color32; 3],
}

const DARK: Palette = Palette {
    frame: Color32::from_rgb(0x20, 0x20, 0x20),
    page: Color32::from_rgb(0x19, 0x19, 0x19),
    line: Color32::from_rgb(0x33, 0x33, 0x33),
    hover: Color32::from_rgb(0x2d, 0x2d, 0x2d),
    field: Color32::from_rgb(0x2b, 0x2b, 0x2b),
    accent: Color32::from_rgb(0x60, 0xcd, 0xff),
    cpu: Color32::from_rgb(0x3f, 0xb2, 0xd0),
    memory: Color32::from_rgb(0x5b, 0x97, 0xf0),
    disk: Color32::from_rgb(0x86, 0xb8, 0x2e),
    network: Color32::from_rgb(0xe2, 0x5a, 0x8c),
    gpu: Color32::from_rgb(0xb0, 0x8a, 0xe8),
    good: Color32::from_rgb(0x6c, 0xcb, 0x5f),
    bad: Color32::from_rgb(0xff, 0x99, 0xa4),
    grid: Color32::from_rgb(0x29, 0x2b, 0x2e),
    heat: [
        Color32::from_rgb(0x10, 0x24, 0x3e),
        Color32::from_rgb(0x0b, 0x38, 0x7e),
        Color32::from_rgb(0x17, 0x5a, 0xd0),
    ],
};

const LIGHT: Palette = Palette {
    frame: Color32::from_rgb(0xf0, 0xf2, 0xf5),
    page: Color32::from_rgb(0xfc, 0xfc, 0xfc),
    line: Color32::from_rgb(0xe2, 0xe2, 0xe2),
    hover: Color32::from_rgb(0xe6, 0xe8, 0xeb),
    field: Color32::WHITE,
    accent: Color32::from_rgb(0x00, 0x5f, 0xb8),
    cpu: Color32::from_rgb(0x11, 0x7d, 0x9b),
    memory: Color32::from_rgb(0x2b, 0x66, 0xc4),
    disk: Color32::from_rgb(0x4d, 0x80, 0x0c),
    network: Color32::from_rgb(0xb8, 0x2f, 0x66),
    gpu: Color32::from_rgb(0x74, 0x46, 0xb8),
    good: Color32::from_rgb(0x0f, 0x7b, 0x0f),
    bad: Color32::from_rgb(0xc4, 0x2b, 0x1c),
    grid: Color32::from_rgb(0xe8, 0xeb, 0xee),
    heat: [
        Color32::from_rgb(0xe8, 0xf2, 0xfb),
        Color32::from_rgb(0xb5, 0xd8, 0xf7),
        Color32::from_rgb(0x6f, 0xb2, 0xec),
    ],
};

impl Palette {
    /// The background for a number. `share` goes from 0 to 1.
    pub fn heat(&self, share: f32) -> Color32 {
        let share = share.clamp(0.0, 1.0) * 2.0;
        let (from, to) = if share < 1.0 { (0, 1) } else { (1, 2) };
        let color = |index: usize| Rgba::from(self.heat[index]);
        lerp(color(from)..=color(to), share - from as f32).into()
    }
}

pub fn palette(ui: &Ui) -> &'static Palette {
    of(ui.visuals().dark_mode)
}

pub fn of(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub fn install(context: &egui::Context) {
    context.set_visuals_of(Theme::Dark, visuals(&DARK, Visuals::dark()));
    context.set_visuals_of(Theme::Light, visuals(&LIGHT, Visuals::light()));
    context.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Heading, crate::fonts::strong(18.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        // Text in the lists is there to click on, not to select.
        style.interaction.selectable_labels = false;
    });
}

fn visuals(palette: &Palette, mut visuals: Visuals) -> Visuals {
    let dark = visuals.dark_mode;
    let (text, weak, button, hovered, selected) = if dark {
        (
            Color32::WHITE,
            Color32::from_gray(0xad),
            Color32::from_gray(0x2f),
            Color32::from_gray(0x3a),
            Color32::from_gray(0x37),
        )
    } else {
        (
            Color32::from_gray(0x1b),
            Color32::from_gray(0x5d),
            Color32::from_gray(0xf0),
            Color32::from_gray(0xe6),
            Color32::from_rgb(0xdc, 0xe4, 0xec),
        )
    };
    visuals.panel_fill = palette.page;
    visuals.window_fill = if dark {
        Color32::from_gray(0x2b)
    } else {
        Color32::WHITE
    };
    visuals.window_stroke = Stroke::new(1.0, palette.line);
    visuals.window_corner_radius = CornerRadius::same(8);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.extreme_bg_color = palette.field;
    visuals.weak_text_color = Some(weak);
    visuals.hyperlink_color = palette.accent;
    visuals.selection.bg_fill = selected;
    visuals.selection.stroke = Stroke::new(1.0, text);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    widgets.inactive.weak_bg_fill = button;
    widgets.inactive.bg_fill = button;
    let edge = Color32::from_gray(if dark { 0x50 } else { 0xb4 });
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.bg_stroke = Stroke::new(1.0, edge);
    }
    // Rows of a list use this too, so it is weaker than a button.
    widgets.hovered.bg_fill = palette.hover;
    widgets.hovered.weak_bg_fill = hovered;
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = CornerRadius::same(4);
        state.fg_stroke.color = text;
        state.expansion = 0.0;
    }
    visuals
}
