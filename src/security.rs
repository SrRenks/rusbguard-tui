#![allow(unsafe_code)]
//! Process-level security gates.
//!
//! `libc::geteuid` is the only unsafe call in this module; it has no
//! preconditions and only reads the process effective UID.

/// Return the effective user ID of the process.
pub fn effective_uid() -> u32 {
    // SAFETY: geteuid has no preconditions and reads a process attribute.
    unsafe { libc::geteuid() }
}

/// Refuse execution as effective UID 0 before terminal or D-Bus use.
pub fn ensure_non_root() -> Result<(), String> {
    ensure_non_root_uid(effective_uid())
}

/// Pure UID policy check used by startup and tests.
pub fn ensure_non_root_uid(uid: u32) -> Result<(), String> {
    if uid == 0 {
        Err(
            "refusing to run as effective UID 0; run as a normal desktop user without sudo or a privileged launcher"
                .to_owned(),
        )
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_uid_zero_is_refused() {
        assert!(ensure_non_root_uid(0).is_err());
        assert!(ensure_non_root_uid(1000).is_ok());
    }

    #[test]
    fn current_test_process_is_not_root() {
        if effective_uid() == 0 {
            assert!(ensure_non_root().is_err());
        } else {
            assert!(ensure_non_root().is_ok());
        }
    }
}
