#![forbid(unsafe_code)]

//! Domain, D-Bus and terminal foundations for a USBGuard interface.
//!
//! The read-only backend trait exposes reads and event subscriptions. The
//! separate mutation backend port accepts only guard-minted, single-use
//! targets; it is not wired into the worker, terminal or TUI in this increment.

pub mod backend;
pub mod domain;
pub mod ui;
pub mod worker;
