//! Puts the font of the computer first, so that the app looks at home.

use egui::{Context, FontData, FontDefinitions, FontFamily, FontId};
use std::sync::Arc;

const STRONG: &str = "strong";

/// `regular` and `semibold` are font files. Without them the fonts of egui show.
pub fn install(context: &Context, regular: Option<Vec<u8>>, semibold: Option<Vec<u8>>) {
    let mut fonts = FontDefinitions::default();
    let built_in = fonts.families[&FontFamily::Proportional].clone();
    let mut strong = built_in.clone();
    for (index, data) in [regular, semibold].into_iter().enumerate() {
        let Some(data) = data else {
            continue;
        };
        let name = format!("system {index}");
        let data = Arc::new(FontData::from_owned(data));
        fonts.font_data.insert(name.clone(), data);
        // The fonts of egui stay behind it, for characters that it lacks.
        if index == 0 {
            let regular = fonts.families.entry(FontFamily::Proportional).or_default();
            regular.insert(0, name.clone());
        }
        strong.insert(0, name);
    }
    fonts
        .families
        .insert(FontFamily::Name(STRONG.into()), strong);
    context.set_fonts(fonts);
}

/// A heavier font, for titles.
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}
