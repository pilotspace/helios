//! `AnthropicConfig` per CONTEXT.md D-02 (version + beta headers + cache
//! policy) and D-08 (`SecretString` API-key posture).
//!
//! Config knobs land here in Plan 03-01 so Plans 03-02 (adapter) and 03-04
//! (`TwoTier` integration) can construct them without editing `lib.rs`. The
//! adapter body itself is stubbed in [`super`]; Plan 03-02 populates it.

use secrecy::SecretString;

use crate::retry::RetryPolicy;

/// Cache-control marker policy per CONTEXT.md D-02.
///
/// Adapter stamps `cache_control: { type: "ephemeral" }` on the terminal
/// system block + terminal tool block according to this setting. Moving
/// the policy out of per-request config matches D-02's locked posture:
/// engine does not think about `cache_control`; adapter owns it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CacheControlPolicy {
    /// Do not emit `cache_control` markers.
    Off,
    /// Mark the terminal `system` block only.
    OnSystem,
    /// Mark the terminal `system` block AND the terminal tool block.
    /// Default — matches Phase 5 ENG-03 prompt-caching recipe.
    #[default]
    OnSystemAndTools,
}

/// Anthropic Messages API adapter config (D-02 + D-08).
///
/// # Fields
///
/// - `base_url` — default `"https://api.anthropic.com"`. Override for
///   wiremock integration tests or alternative endpoints.
/// - `api_key` — wrapped in [`SecretString`] per D-08; adapter's `Debug`
///   impl omits this field entirely.
/// - `api_version` — Anthropic wire-version header, default `"2023-06-01"`.
/// - `beta_headers` — additional `anthropic-beta` comma-delimited values,
///   e.g. `"prompt-caching-2024-07-31"`. Empty vec by default.
/// - `cache_control` — see [`CacheControlPolicy`]. Default
///   [`CacheControlPolicy::OnSystemAndTools`].
/// - `model_id` — e.g. `"claude-opus-4-7"`. Adapter uses this verbatim in
///   the `model` field of the request JSON.
/// - `retry_policy` — D-04 retry configuration; defaults to
///   [`RetryPolicy::default()`].
///
/// # Debug
///
/// Manual `Debug` impl omits `api_key` entirely (`SecretString`'s own
/// `Debug` would render `SecretBox<str>([REDACTED])` but omitting keeps
/// bug reports tight; mirrors `helios-memory/src/config.rs:62-72`).
#[derive(Clone)]
pub struct AnthropicConfig {
    /// Base URL of the Messages API.
    pub base_url: String,
    /// Anthropic API key (D-08 — never `Clone`, wrapped in `Arc` at the
    /// registry boundary if needed).
    pub api_key: SecretString,
    /// Anthropic wire-version header.
    pub api_version: &'static str,
    /// Extra `anthropic-beta` header values (joined comma-delimited).
    pub beta_headers: Vec<String>,
    /// Cache-control marker policy.
    pub cache_control: CacheControlPolicy,
    /// Model identifier, e.g. `"claude-opus-4-7"`.
    pub model_id: String,
    /// Retry policy for transient failures.
    pub retry_policy: RetryPolicy,
}

impl AnthropicConfig {
    /// Construct with sensible defaults and the caller-supplied `api_key`
    /// + `model_id`. Mirrors D-02 defaults.
    #[must_use]
    pub fn new(api_key: SecretString, model_id: impl Into<String>) -> Self {
        Self {
            base_url: "https://api.anthropic.com".to_owned(),
            api_key,
            api_version: "2023-06-01",
            beta_headers: Vec::new(),
            cache_control: CacheControlPolicy::OnSystemAndTools,
            model_id: model_id.into(),
            retry_policy: RetryPolicy::default(),
        }
    }
}

/// Manual [`Debug`] impl — omits `api_key` per threat T-03-01-01
/// (information-disclosure mitigation).
///
/// Exposes all other fields since they are helpful in bug reports
/// (`base_url` for endpoint drift, `api_version` for header drift,
/// `model_id` for model drift, `beta_headers` for feature-flag drift,
/// `cache_control` for caching-policy drift).
#[allow(clippy::missing_fields_in_debug)]
impl std::fmt::Debug for AnthropicConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicConfig")
            .field("base_url", &self.base_url)
            .field("api_version", &self.api_version)
            .field("model_id", &self.model_id)
            .field("beta_headers", &self.beta_headers)
            .field("cache_control", &self.cache_control)
            .field("retry_policy", &self.retry_policy)
            // api_key deliberately omitted (T-03-01-01 mitigation).
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{AnthropicConfig, CacheControlPolicy};
    use secrecy::SecretString;

    fn sample_config() -> AnthropicConfig {
        AnthropicConfig::new(
            SecretString::from("sk-ant-deadbeef-cafe-1234567890".to_owned()),
            "claude-opus-4-7",
        )
    }

    #[test]
    fn new_applies_d02_defaults() {
        let c = sample_config();
        assert_eq!(c.base_url, "https://api.anthropic.com");
        assert_eq!(c.api_version, "2023-06-01");
        assert_eq!(c.model_id, "claude-opus-4-7");
        assert!(c.beta_headers.is_empty());
        assert_eq!(c.cache_control, CacheControlPolicy::OnSystemAndTools);
    }

    #[test]
    fn default_cache_policy_is_on_system_and_tools() {
        // D-02 locks default to `OnSystemAndTools`.
        assert_eq!(
            CacheControlPolicy::default(),
            CacheControlPolicy::OnSystemAndTools
        );
    }

    #[test]
    fn debug_does_not_leak_api_key_material() {
        // T-03-01-01 mitigation — raw key bytes must NOT appear in Debug.
        let c = sample_config();
        let s = format!("{c:?}");
        assert!(
            !s.contains("sk-ant-deadbeef"),
            "Debug leaked api_key raw bytes: {s}"
        );
        assert!(
            !s.contains("cafe-1234567890"),
            "Debug leaked api_key raw bytes: {s}"
        );
        assert!(
            !s.contains("api_key"),
            "Debug must omit api_key field entirely: {s}"
        );
    }

    #[test]
    fn debug_exposes_non_secret_config_fields() {
        // Bug-report friendliness: non-secret fields DO show.
        let c = sample_config();
        let s = format!("{c:?}");
        assert!(s.contains("base_url"), "{s}");
        assert!(s.contains("api_version"), "{s}");
        assert!(s.contains("model_id"), "{s}");
        assert!(s.contains("claude-opus-4-7"), "{s}");
    }

    #[test]
    fn clone_preserves_all_config_fields() {
        let c = sample_config();
        let d = c.clone();
        assert_eq!(c.base_url, d.base_url);
        assert_eq!(c.api_version, d.api_version);
        assert_eq!(c.model_id, d.model_id);
        assert_eq!(c.cache_control, d.cache_control);
    }

    #[test]
    fn cache_control_policy_debug_emits_variant_name() {
        let s = format!("{:?}", CacheControlPolicy::OnSystemAndTools);
        assert_eq!(s, "OnSystemAndTools");
        let s = format!("{:?}", CacheControlPolicy::Off);
        assert_eq!(s, "Off");
    }
}
