#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-core` — placeholder. Pure domain types, errors, typestate, and trait
//! contracts land in Plan 02 (domain types), Plan 03 (typestate), and Plan 04
//! (trait contracts) of Phase 1.

/// Placeholder — prevents `cargo build --workspace` from yielding an empty-lib warning.
#[must_use]
pub const fn placeholder() -> &'static str {
    "helios-core"
}

#[cfg(test)]
mod tests {
    use super::placeholder;

    #[test]
    fn placeholder_returns_crate_name() {
        assert_eq!(placeholder(), "helios-core");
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
