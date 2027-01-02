use super::{CLASSIC, PRESETS, Palette, Preset, of, visuals};
use egui::{Color32, Context, Id, Rgba, Theme, ThemePreference, Ui, Visuals, vec2};

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub(super) enum Corners {
    Sharp,
    #[default]
    Soft,
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Appearance {
    pub(super) mode: ThemePreference,
    pub(super) preset: &'static Preset,
    pub(super) accent: Option<Color32>,
    pub(super) compact: bool,
    pub(super) corners: Corners,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: ThemePreference::System,
            preset: &CLASSIC,
            accent: None,
            compact: false,
            corners: Corners::Soft,
        }
    }
}

impl Appearance {
    pub(crate) fn load(saved: &dyn Fn(&str) -> Option<String>) -> Self {
        let name = saved("palette").unwrap_or_default();
        let accent = saved("accent")
            .filter(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            .and_then(|s| u32::from_str_radix(&s, 16).ok())
            .map(super::palettes::rgb);
        Self {
            mode: match saved("theme").as_deref() {
                Some("dark") => ThemePreference::Dark,
                Some("light") => ThemePreference::Light,
                _ => ThemePreference::System,
            },
            preset: PRESETS
                .iter()
                .find(|one| one.name == name)
                .unwrap_or(&CLASSIC),
            accent,
            compact: saved("density").as_deref() == Some("compact"),
            corners: match saved("corners").as_deref() {
                Some("sharp") => Corners::Sharp,
                Some("round") => Corners::Round,
                _ => Corners::Soft,
            },
        }
    }

    pub(crate) fn save(&self, keep: &mut dyn FnMut(&str, String)) {
        let mode = match self.mode {
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
            ThemePreference::System => "system",
        };
        let corners = match self.corners {
            Corners::Sharp => "sharp",
            Corners::Soft => "soft",
            Corners::Round => "round",
        };
        keep("theme", mode.into());
        keep("palette", self.preset.name.into());
        keep("accent", self.accent.map_or_else(String::new, hex));
        keep(
            "density",
            if self.compact {
                "compact"
            } else {
                "comfortable"
            }
            .into(),
        );
        keep("corners", corners.into());
    }

    pub(crate) fn apply(self, context: &Context) {
        context.set_theme(self.mode);
        // Keep both ready so a change of OS mode needs no application event.
        for (theme, base) in [
            (Theme::Light, Visuals::light()),
            (Theme::Dark, Visuals::dark()),
        ] {
            let colors = self.colors(base.dark_mode);
            context.data_mut(|data| data.insert_temp(id(base.dark_mode), colors));
            context.style_mut_of(theme, |style| {
                style.visuals = visuals(&colors, base);
                style.spacing.item_spacing = if self.compact {
                    vec2(6.0, 4.0)
                } else {
                    vec2(8.0, 6.0)
                };
                style.spacing.button_padding = if self.compact {
                    vec2(8.0, 3.0)
                } else {
                    vec2(10.0, 5.0)
                };
            });
        }
        context.request_repaint();
    }

    pub(super) fn colors(self, dark: bool) -> Palette {
        let mut p = *of(dark);
        p.row = if self.compact { 21.0 } else { 25.0 };
        (p.control, p.card) = match self.corners {
            Corners::Sharp => (0, 0),
            Corners::Soft => (4, 8),
            Corners::Round => (14, 18),
        };
        let preset = self.preset;
        let ink = if dark {
            Color32::WHITE
        } else {
            Color32::from_gray(20)
        };
        if *preset != CLASSIC {
            p.page = if dark { preset.dark } else { preset.light };
            p.frame = p.page.lerp_to_gamma(ink, 0.045);
            p.line = p.page.lerp_to_gamma(ink, 0.16);
            p.grid = p.page.lerp_to_gamma(ink, 0.105);
            p.field = if dark {
                p.page.lerp_to_gamma(ink, 0.08)
            } else {
                Color32::WHITE
            };
            p.accent = preset.primary;
            p.cpu = readable(preset.primary, p.page, dark, 3.0);
            p.memory = readable(preset.secondary, p.page, dark, 3.0);
            p.gpu = readable(preset.accent, p.page, dark, 3.0);
            p.disk = readable(p.disk, p.page, dark, 3.0);
            p.network = readable(p.network, p.page, dark, 3.0);
        }
        if *preset != CLASSIC || self.accent.is_some() {
            p.accent = readable(self.accent.unwrap_or(p.accent), p.frame, dark, 4.5);
            p.hover = p.frame.lerp_to_gamma(p.accent, 0.14);
            // A white or black accent must still leave room for the number.
            let text = if dark {
                Color32::WHITE
            } else {
                Color32::from_gray(27)
            };
            let mut weight = 0.55;
            while contrast(p.page.lerp_to_gamma(p.accent, weight), text) < 4.7 {
                weight -= 0.025;
            }
            p.heat = [0.16, 0.5, 1.0].map(|t| p.page.lerp_to_gamma(p.accent, t * weight));
        }
        p
    }
}

pub(super) fn hex(c: Color32) -> String {
    format!("{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

fn id(dark: bool) -> Id {
    Id::unique(("task manager palette", dark))
}

pub fn palette(ui: &Ui) -> Palette {
    let dark = ui.visuals().dark_mode;
    ui.ctx()
        .data(|data| data.get_temp(id(dark)))
        .unwrap_or_else(|| *of(dark))
}

fn contrast(a: Color32, b: Color32) -> f32 {
    let luminance = |c| {
        let c = Rgba::from(c);
        0.2126 * c.r() + 0.7152 * c.g() + 0.0722 * c.b() + 0.05
    };
    let (a, b) = (luminance(a), luminance(b));
    a.max(b) / a.min(b)
}

pub(super) fn readable(color: Color32, surface: Color32, dark: bool, ratio: f32) -> Color32 {
    let ink = if dark { Color32::WHITE } else { Color32::BLACK };
    for step in 0..20 {
        let candidate = color.lerp_to_gamma(ink, step as f32 / 20.0);
        if contrast(candidate, surface) >= ratio {
            return candidate;
        }
    }
    ink
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_or_invalid_settings_keep_the_known_mode() {
        let loaded =
            Appearance::load(&|key| Some(if key == "theme" { "dark" } else { "+abcde" }.into()));
        assert_eq!(
            loaded,
            Appearance {
                mode: ThemePreference::Dark,
                ..Appearance::default()
            }
        );
    }

    #[test]
    fn choices_survive_restart_and_reset() {
        let mut storage = std::collections::HashMap::new();
        for choice in [
            Appearance {
                mode: ThemePreference::Light,
                preset: &PRESETS[4],
                accent: Some(Color32::from_rgb(0, 90, 12)),
                compact: true,
                corners: Corners::Round,
            },
            Appearance::default(),
        ] {
            choice.save(&mut |key, value| {
                storage.insert(key.to_owned(), value);
            });
            assert_eq!(Appearance::load(&|key| storage.get(key).cloned()), choice);
        }
    }

    #[test]
    fn every_palette_keeps_numbers_and_charts_legible() {
        for preset in PRESETS {
            for dark in [false, true] {
                for accent in [None, Some(Color32::WHITE), Some(Color32::BLACK)] {
                    let p = Appearance {
                        preset,
                        accent,
                        ..Appearance::default()
                    }
                    .colors(dark);
                    let text = if dark {
                        Color32::WHITE
                    } else {
                        Color32::from_gray(27)
                    };
                    assert!(contrast(p.accent, p.frame) >= 4.5, "{} accent", preset.name);
                    for color in [p.cpu, p.memory, p.disk, p.network, p.gpu] {
                        assert!(
                            contrast(color, p.page) >= 3.0,
                            "{} chart {color:?}",
                            preset.name
                        );
                    }
                    for step in 0..=10 {
                        assert!(
                            contrast(text, p.heat(step as f32 / 10.0)) >= 4.5,
                            "{} heat {dark} {accent:?} {step}",
                            preset.name
                        );
                    }
                }
            }
        }
    }
}
