//! `OpenAI` Chat Completions SSE adapter.
//!
//! **Stub body — populated by Plan 03-03.** This file is committed in
//! Plan 03-01 so `lib.rs` can declare `pub mod openai;` and reserve the
//! `OpenAIModel` type name; Plans 03-03 (SSE wire) and 03-04 (`TwoTier`
//! integration) populate the body without touching `lib.rs`.

pub mod config;

pub use config::OpenAIConfig;

/// `OpenAI` Chat Completions API adapter.
///
/// # Status
///
/// Plan 03-01 ships this as a zero-size reservation so downstream plans
/// (03-03 body, 03-04 integration tests) can name the type without
/// touching this crate's `lib.rs`. Plan 03-03 adds fields
/// (`reqwest::Client`, `config`, `spec`) + `new()` + `impl Model` +
/// manual masked `Debug`.
#[allow(dead_code)]
#[allow(clippy::empty_structs_with_brackets)]
pub struct OpenAIModel {
    _plan_03_03_will_populate: (),
}

#[cfg(test)]
mod tests {
    use super::OpenAIConfig;
    use secrecy::SecretString;

    #[test]
    fn openai_config_reserved_surface_compiles() {
        // Smoke check — prove `OpenAIConfig` is re-exported at the
        // module root so `helios_provider::openai::OpenAIConfig`
        // resolves for Plans 03-03 / 03-04.
        let _c = OpenAIConfig::new(
            SecretString::from("sk-openai-placeholder".to_owned()),
            "gpt-5",
        );
    }
}
