//! Where the font of this system is.

use std::fs;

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

/// The regular and the semibold font, as far as the system has them.
pub fn read() -> [Option<Vec<u8>>; 2] {
    FILES.map(|files| files.iter().find_map(|file| fs::read(file).ok()))
}
