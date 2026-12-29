#![deny(unsafe_code)]

//! Domain, D-Bus and terminal foundations for a USBGuard interface.
//!
//! The read-only backend trait exposes reads and event subscriptions. The
//! separate mutation backend port accepts only guard-minted, single-use
//! targets minted by the engine.

pub mod backend;
pub mod domain;
pub mod security;
pub mod signal_guard;
pub mod terminal_guard;
pub mod tty_agent;
pub mod ui;
pub mod worker;
