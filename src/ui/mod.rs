//! Terminal presentation only. No backend handle or mutation operation is
//! reachable from this module.

pub mod app;
pub mod modal;
pub mod privacy;
pub mod render;
pub mod session;
pub mod text;
pub mod theme;
pub mod views;

#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_review;

pub use app::{App, Tab, UiAction};
pub use render::{MIN_TERMINAL_HEIGHT, MIN_TERMINAL_WIDTH, render};
pub use theme::{ColorMode, ColorPolicy, Theme};
