//! Finds the icon that a program shows on the desktop.
//!
//! Lookups read files, so call them away from the thread that draws.

#[cfg(any(target_os = "macos", test))]
mod icns;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::Icons;
#[cfg(target_os = "macos")]
pub use macos::Icons;
#[cfg(windows)]
pub use windows::Icons;

/// An icon in the form that the system keeps it in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Icon {
    /// The bytes of a PNG file.
    Png(Vec<u8>),
    /// Four bytes for each pixel, from the top left. Alpha is not multiplied in.
    Rgba { size: [usize; 2], pixels: Vec<u8> },
}

/// Large enough for a screen with double the usual density.
#[cfg(any(windows, target_os = "linux"))]
const SIZE: u32 = 48;
