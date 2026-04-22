#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-sdk-py` — placeholder. The `PyO3` bindings (abi3-py39, single wheel
//! for Python 3.9–3.13) land alongside the CLI/TUI phases.

/// Placeholder — prevents `cargo build --workspace` from yielding an empty-lib warning.
#[must_use]
pub const fn placeholder() -> &'static str {
    "helios-sdk-py"
}

#[cfg(test)]
mod tests {
    use super::placeholder;

    #[test]
    fn placeholder_returns_crate_name() {
        assert_eq!(placeholder(), "helios-sdk-py");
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
