#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-eval` — placeholder. The SWE-Bench Pro, τ-Bench, and GAIA benchmark
//! runners land in Phase 7.

/// Placeholder — prevents `cargo build --workspace` from yielding an empty-lib warning.
#[must_use]
pub const fn placeholder() -> &'static str {
    "helios-eval"
}

#[cfg(test)]
mod tests {
    use super::placeholder;

    #[test]
    fn placeholder_returns_crate_name() {
        assert_eq!(placeholder(), "helios-eval");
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
