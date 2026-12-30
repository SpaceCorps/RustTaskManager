//! The pages of the task manager. It draws into any `egui` window, and shows
//! whichever computer its [`Source`](rtm_source::Source) reads.

mod actions;
mod app;
mod chart;
pub mod fonts;
mod glyph;
mod history;
mod icons;
mod list;
mod performance;
mod ports;
mod settings;
mod start;
pub mod theme;
mod widgets;

pub use app::{App, NAME};
pub use icons::{Icons, NoIcons};
