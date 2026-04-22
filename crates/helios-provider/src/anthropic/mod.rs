//! Anthropic Messages SSE adapter.
//!
//! **Stub body — populated by Plan 03-02.** This file is committed in
//! Plan 03-01 so `lib.rs` can declare `pub mod anthropic;` and reserve
//! the `AnthropicModel` type name; Plans 03-02 (SSE wire) and 03-04
//! (`TwoTier` integration) populate the body without touching `lib.rs`.
//!
//! The [`config`] submodule ships now because Plan 03-02's adapter plus
//! Plan 03-04's `TwoTierModel` integration tests both construct
//! `AnthropicConfig` values before the adapter body lands.

pub mod config;

pub use config::{AnthropicConfig, CacheControlPolicy};

/// Anthropic Messages API adapter.
///
/// # Status
///
/// Plan 03-01 ships this as a zero-size reservation so downstream plans
/// (03-02 body, 03-04 integration tests) can name the type without
/// touching this crate's `lib.rs`. Plan 03-02 adds fields
/// (`reqwest::Client`, `config`, `spec`) + `new()` + `impl Model` +
/// manual masked `Debug`.
///
/// The stub deliberately contains no fields and no methods — attempting
/// to construct one outside Plan 03-02 is a compile-time prompt to the
/// executor that the body has not yet landed.
#[allow(dead_code)]
#[allow(clippy::empty_structs_with_brackets)]
pub struct AnthropicModel {
    _plan_03_02_will_populate: (),
}

#[cfg(test)]
mod tests {
    use super::{AnthropicConfig, CacheControlPolicy};
    use secrecy::SecretString;

    #[test]
    fn anthropic_config_reserved_surface_compiles() {
        // Smoke check — prove `AnthropicConfig` is re-exported at the
        // module root so `helios_provider::anthropic::AnthropicConfig`
        // resolves for Plans 03-02 / 03-04.
        let _c = AnthropicConfig::new(
            SecretString::from("sk-ant-placeholder".to_owned()),
            "claude-opus-4-7",
        );
    }

    #[test]
    fn cache_control_policy_reserved_surface_compiles() {
        let _p = CacheControlPolicy::default();
    }
}
