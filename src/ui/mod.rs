//! Terminal presentation only. No backend handle or mutation operation is
//! reachable from this module.

pub mod app;
pub mod render;
pub mod text;
pub mod views;

pub use app::{App, Tab, UiAction};
pub use render::render;
