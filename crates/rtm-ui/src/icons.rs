//! The icons of programs, which only the computer that runs them has.

use egui::{Context, load::SizedTexture};

pub trait Icons {
    /// Takes over what has been loaded since the last frame.
    fn update(&mut self, context: &Context);
    /// `None` while an icon loads, and for a program without one.
    fn get(&mut self, path: &str) -> Option<SizedTexture>;
}

/// Every program gets the same symbol.
pub struct NoIcons;

impl Icons for NoIcons {
    fn update(&mut self, _: &Context) {}

    fn get(&mut self, _: &str) -> Option<SizedTexture> {
        None
    }
}
