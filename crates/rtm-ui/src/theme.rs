//! Application palettes and the matching egui controls.

mod appearance;
mod palettes;
mod picker;

pub(crate) use appearance::Appearance;
pub use appearance::palette;
use palettes::{CLASSIC, PRESETS, Preset};

use egui::{self, Color32, CornerRadius, FontId, Rgba, Stroke, TextStyle, Visuals, lerp};

/// Each resource keeps its color on every page.
#[derive(Clone, Copy)]
pub struct Palette {
    pub(crate) row: f32,
    pub(crate) control: u8,
    pub(crate) card: u8,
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
    row: 25.0,
    control: 4,
    card: 8,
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
    row: 25.0,
    control: 4,
    card: 8,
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

pub fn of(dark: bool) -> &'static Palette {
    if dark { &DARK } else { &LIGHT }
}

pub fn install(context: &egui::Context) {
    Appearance::default().apply(context);
    context.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(12.0)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Heading, crate::fonts::strong(18.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        // Text in the lists is there to click on, not to select.
        style.interaction.selectable_labels = false;
    });
}

fn visuals(palette: &Palette, mut visuals: Visuals) -> Visuals {
    let dark = visuals.dark_mode;
    let text = if dark {
        Color32::WHITE
    } else {
        Color32::from_gray(27)
    };
    let weak = palette.page.lerp_to_gamma(text, 0.75);
    let button = palette.frame.lerp_to_gamma(text, 0.05);
    let selected = palette.page.lerp_to_gamma(palette.accent, 0.23);
    visuals.panel_fill = palette.page;
    visuals.window_fill = palette.field;
    visuals.error_fg_color = palette.bad;
    visuals.text_cursor.stroke.color = palette.accent;
    visuals.faint_bg_color = palette.frame;
    visuals.window_stroke = Stroke::new(1.0, palette.line);
    visuals.window_corner_radius = CornerRadius::same(palette.card);
    visuals.menu_corner_radius = CornerRadius::same(palette.card);
    visuals.extreme_bg_color = palette.field;
    visuals.weak_text_color = Some(weak);
    visuals.hyperlink_color = palette.accent;
    visuals.selection.bg_fill = selected;
    visuals.selection.stroke = Stroke::new(1.0, text);
    let widgets = &mut visuals.widgets;
    widgets.noninteractive.bg_stroke = Stroke::new(1.0, palette.line);
    widgets.inactive.weak_bg_fill = button;
    widgets.inactive.bg_fill = button;
    let edge = palette.page.lerp_to_gamma(text, 0.28);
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
    widgets.hovered.weak_bg_fill = palette.hover;
    widgets.hovered.bg_stroke.color = palette.accent;
    for state in [&mut widgets.active, &mut widgets.open] {
        state.bg_fill = selected;
        state.weak_bg_fill = selected;
        state.bg_stroke.color = palette.accent;
    }
    for state in [
        &mut widgets.noninteractive,
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = CornerRadius::same(palette.control);
        state.fg_stroke.color = text;
        state.expansion = 0.0;
    }
    visuals
}
