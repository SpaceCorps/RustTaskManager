//! What to show and how to write it, without a UI toolkit. The desktop app and
//! the command line share it.

pub mod chart;
pub mod format;
mod rows;

pub use rows::{Layout, Query, Row, SortKey, Totals, descendants, rows};
