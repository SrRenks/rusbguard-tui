#![forbid(unsafe_code)]

//! Read-only foundation for a USBGuard D-Bus terminal interface.
//!
//! Phase 1 exposes only read operations and event subscriptions. Device and
//! policy mutations are deliberately not part of the backend trait.

pub mod backend;
pub mod domain;
pub mod ui;
