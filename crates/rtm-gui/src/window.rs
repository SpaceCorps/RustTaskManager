//! Gives the title bar of Windows 11 the color of the app.

use eframe::Frame;
use rtm_ui::theme;

#[derive(Default)]
pub struct TitleBar {
    /// Whether the bar is dark now. `None` before the first frame.
    dark: Option<bool>,
}

impl TitleBar {
    pub fn update(&mut self, frame: &Frame, dark: bool) {
        if self.dark != Some(dark) {
            self.dark = Some(dark);
            paint(frame, dark);
        }
    }
}

#[cfg(windows)]
fn paint(frame: &Frame, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Graphics::Dwm::{
        DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute,
    };

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return;
    };
    let [red, green, blue, _] = theme::of(dark).frame.to_array();
    let color = u32::from_le_bytes([red, green, blue, 0]);
    for (attribute, value) in [
        (DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark)),
        (DWMWA_CAPTION_COLOR, color),
    ] {
        // SAFETY: the window is open, and both attributes take four bytes.
        // Windows 10 does not know the color and refuses it, which is fine.
        unsafe {
            DwmSetWindowAttribute(
                handle.hwnd.get() as _,
                attribute as u32,
                (&raw const value).cast(),
                size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(windows))]
fn paint(_: &Frame, dark: bool) {
    let _ = theme::of(dark);
}
