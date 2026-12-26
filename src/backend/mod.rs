//! USBGuard integration adapters.

pub mod dbus;

pub use dbus::{DbusBackend, MUTATION_TIMEOUT};
