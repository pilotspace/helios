#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-tui` — placeholder. The ratatui interactive mode (transcript +
//! plan-tree + approval modal) lands in Phase 9.

/// Placeholder — prevents `cargo build --workspace` from yielding an empty-lib warning.
#[must_use]
pub const fn placeholder() -> &'static str {
    "helios-tui"
}

#[cfg(test)]
mod tests {
    use super::placeholder;

    #[test]
    fn placeholder_returns_crate_name() {
        assert_eq!(placeholder(), "helios-tui");
    }

    #[test]
    fn placeholder_not_empty() {
        assert!(!placeholder().is_empty());
    }

    #[test]
    fn placeholder_is_stable() {
        assert_eq!(placeholder(), placeholder());
    }
}
