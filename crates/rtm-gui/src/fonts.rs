//! Uses the font of the system, so that the app looks at home.

use eframe::egui::{Context, FontData, FontDefinitions, FontFamily, FontId};
use std::{fs, sync::Arc};

/// Regular and semibold files, from the most to the least wanted.
#[cfg(windows)]
const FILES: [&[&str]; 2] = [
    &[r"C:\Windows\Fonts\segoeui.ttf"],
    &[r"C:\Windows\Fonts\seguisb.ttf"],
];
#[cfg(target_os = "macos")]
const FILES: [&[&str]; 2] = [
    &["/System/Library/Fonts/SFNS.ttf"],
    &["/System/Library/Fonts/SFNS.ttf"],
];
#[cfg(target_os = "linux")]
const FILES: [&[&str]; 2] = [
    &[
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/open-sans/OpenSans-Regular.ttf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-Regular.ttf",
    ],
    &[
        "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
        "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
        "/usr/share/fonts/truetype/open-sans/OpenSans-Semibold.ttf",
        "/usr/share/fonts/truetype/ubuntu/Ubuntu-M.ttf",
        "/usr/share/fonts/truetype/crosextra/Carlito-Bold.ttf",
    ],
];

const STRONG: &str = "strong";

pub fn install(context: &Context) {
    let mut fonts = FontDefinitions::default();
    let built_in = fonts.families[&FontFamily::Proportional].clone();
    let mut strong = built_in.clone();
    for (index, files) in FILES.into_iter().enumerate() {
        let Some(data) = files.iter().find_map(|file| fs::read(file).ok()) else {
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
