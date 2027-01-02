//! Reads GPUs on Windows. The graphics kernel lists them with their memory and
//! temperature, and the performance counters tell how busy they are. Neither
//! needs administrator rights or a library of the maker of the card.

pub mod instance;

#[cfg(windows)]
mod adapters;
#[cfg(windows)]
mod counters;
#[cfg(windows)]
mod gpus;

#[cfg(windows)]
pub use gpus::Gpus;
