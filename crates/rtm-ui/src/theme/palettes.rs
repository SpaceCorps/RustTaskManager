//! Paired surface colors and three inks for each theme. The inks are
//! adjusted for contrast against the active surface when the theme changes.

use egui::Color32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Preset {
    pub name: &'static str,
    pub light: Color32,
    pub dark: Color32,
    pub primary: Color32,
    pub secondary: Color32,
    pub accent: Color32,
}

pub(super) const fn rgb(value: u32) -> Color32 {
    let [_, r, g, b] = value.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const fn preset(
    name: &'static str,
    light: u32,
    dark: u32,
    primary: u32,
    secondary: u32,
    accent: u32,
) -> Preset {
    Preset {
        name,
        light: rgb(light),
        dark: rgb(dark),
        primary: rgb(primary),
        secondary: rgb(secondary),
        accent: rgb(accent),
    }
}

pub(super) const CLASSIC: Preset =
    preset("Classic", 0xfcfcfc, 0x191919, 0x005fb8, 0x117d9b, 0x7446b8);
pub(super) const PRESETS: &[Preset] = &[
    CLASSIC,
    preset("Nord", 0xeef2f7, 0x2e3440, 0x5e81ac, 0x88c0d0, 0xb48ead),
    preset("Forest", 0xf0f8f2, 0x11281f, 0x24ad66, 0x11a5a0, 0xd09728),
    preset("Sunset", 0xfff3ed, 0x241e36, 0xf26550, 0xcb63ac, 0x768cef),
    preset("Dracula", 0xf7f4ff, 0x282a36, 0xbe91fa, 0xff79c6, 0x38ca94),
    preset("Coffee", 0xfbf4ed, 0x251c22, 0xc98b55, 0x9284c6, 0x5cb6b3),
    preset("Cupcake", 0xfdf7f5, 0x2c232e, 0x46bdb1, 0xe480b2, 0xe7a33b),
    preset(
        "Synthwave",
        0xffeffe,
        0x211448,
        0xfa5ad5,
        0x48d8ed,
        0xf5c63a,
    ),
    preset("Abyss", 0xedf8fa, 0x071c2a, 0x20cfc1, 0x778ff2, 0xd19bf8),
    preset("Acid", 0xf6ffe1, 0x1e2310, 0xc52af5, 0xf28d13, 0x65bc05),
    preset("Aqua", 0xe6faff, 0x123975, 0x12d8d0, 0xb68bfa, 0xf5bd4b),
    preset("Autumn", 0xfff6e8, 0x302018, 0xb23831, 0xcf762c, 0x648149),
    preset("Black", 0xf3f3f3, 0x000000, 0x888888, 0x476d90, 0xa68068),
    preset(
        "Bumblebee",
        0xfffbed,
        0x2b2410,
        0xf2ba18,
        0xea8814,
        0x9d5182,
    ),
    preset("Business", 0xf2f5f8, 0x1c242c, 0x2774b7, 0x719cb8, 0xe87a42),
    preset(
        "Caramel Latte",
        0xfff1de,
        0x35251c,
        0x99562b,
        0xbf8243,
        0x59808d,
    ),
    preset("CMYK", 0xfafafa, 0x20232b, 0x009bdb, 0xe4007f, 0xe7bd00),
    preset(
        "Corporate",
        0xf8faff,
        0x172439,
        0x3268e2,
        0x617796,
        0x0bab92,
    ),
    preset(
        "Cyberpunk",
        0xfff9a6,
        0x272338,
        0xff477d,
        0x04bbce,
        0x8048ff,
    ),
    preset("Dim", 0xeef1f4, 0x293340, 0x7ad4ba, 0xe795af, 0xafa1f6),
    preset("Emerald", 0xf3fbf9, 0x0e2c2c, 0x13b783, 0x4984d3, 0xeb7057),
    preset("Fantasy", 0xfbf8ff, 0x281e37, 0x8827b8, 0x278ac2, 0xe09032),
    preset("Garden", 0xf5f6ef, 0x242c20, 0xb14b73, 0x64854a, 0xc88243),
    preset(
        "Halloween",
        0xfff4e3,
        0x201c1a,
        0xff870e,
        0x9e59cc,
        0x73ae25,
    ),
    preset("Lemonade", 0xf8fcdf, 0x232e13, 0x679725, 0xd6ac08, 0xd16850),
    preset("Lo-Fi", 0xffffff, 0x171717, 0x272727, 0x697281, 0x966d50),
    preset("Luxury", 0xfcf7ed, 0x140f1b, 0xd4ac59, 0x7261c8, 0xb64c75),
    preset("Night", 0xf0f6ff, 0x0e172c, 0x38bdf8, 0x818cf8, 0xeb60ab),
    preset("Pastel", 0xfff9fc, 0x332935, 0xcd93de, 0x79c6b8, 0xeb967b),
    preset("Retro", 0xf5ebcc, 0x322d26, 0xdf7662, 0x419589, 0xcb992c),
    preset("Silk", 0xf8f6f3, 0x282523, 0x645651, 0x786ba3, 0x428e88),
    preset(
        "Valentine",
        0xffecf3,
        0x381c2a,
        0xe64181,
        0x9d60d7,
        0x27adb0,
    ),
    preset("Winter", 0xf3f9ff, 0x132440, 0x1362dd, 0x559acb, 0x8647bd),
    preset(
        "Wireframe",
        0xffffff,
        0x121212,
        0x535353,
        0x75859a,
        0xa47c6d,
    ),
];
