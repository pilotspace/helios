//! `OpenAIConfig` per CONTEXT.md D-03 (Chat Completions only, usage-on)
//! and D-08 (`SecretString` API-key posture).
//!
//! Landing in Plan 03-01 so Plans 03-03 (adapter) and 03-04 (`TwoTier`
//! integration) can construct values without editing `lib.rs`.
//!
//! # Locked invariants
//!
//! Per D-03: `stream_options.include_usage = true` and
//! `stream_options.include_obfuscation = false` are **hardcoded** in the
//! Plan 03-03 request builder; they are NOT config knobs here (opt-in
//! usage would silently zero Phase 7 cost tracking).

use reqwest::header::{HeaderName, HeaderValue};
use secrecy::SecretString;

use crate::retry::RetryPolicy;

/// `OpenAI` Chat Completions adapter config (D-03 + D-08).
///
/// # Fields
///
/// - `base_url` — default `"https://api.openai.com"`.
/// - `api_key` — wrapped in [`SecretString`] per D-08.
/// - `organization` — optional `OpenAI-Organization` header value.
/// - `model_id` — e.g. `"gpt-5"`.
/// - `retry_policy` — D-04 defaults.
///
/// # Debug
///
/// Manual `Debug` impl omits `api_key` (threat T-03-01-01 mitigation);
/// exposes `base_url`, `organization`, `model_id`, `retry_policy`.
#[derive(Clone)]
pub struct OpenAIConfig {
    /// Base URL of the Chat Completions API.
    pub base_url: String,
    /// `OpenAI` API key (D-08).
    pub api_key: SecretString,
    /// Optional organization header (`OpenAI-Organization`).
    pub organization: Option<String>,
    /// Model identifier, e.g. `"gpt-5"`.
    pub model_id: String,
    /// Retry policy for transient failures.
    pub retry_policy: RetryPolicy,
    /// Extra HTTP headers injected on every outbound request.
    ///
    /// Empty by default. Used by the `helios_provider::openrouter` wrapper
    /// to inject `HTTP-Referer` + `X-Title` identification headers (D-31 —
    /// `OpenRouter` is OpenAI-API-compatible, reuses this adapter by
    /// constructing an `OpenAIConfig` with `base_url` pointed at
    /// `OpenRouter` and these two extra headers).
    pub extra_headers: Vec<(HeaderName, HeaderValue)>,
}

impl OpenAIConfig {
    /// Construct with sensible defaults and the caller-supplied `api_key`
    /// + `model_id`. Matches D-03 defaults (no organization, default
    ///   retry, default `base_url`).
    #[must_use]
    pub fn new(api_key: SecretString, model_id: impl Into<String>) -> Self {
        Self {
            base_url: "https://api.openai.com".to_owned(),
            api_key,
            organization: None,
            model_id: model_id.into(),
            retry_policy: RetryPolicy::default(),
            extra_headers: Vec::new(),
        }
    }

    /// Append an extra HTTP header to the outbound request. Chainable
    /// builder form — default empty vector so existing call sites compile
    /// unchanged.
    #[must_use]
    pub fn with_extra_header(mut self, name: HeaderName, value: HeaderValue) -> Self {
        self.extra_headers.push((name, value));
        self
    }
}

/// Manual [`Debug`] impl — omits `api_key` per threat T-03-01-01.
#[allow(clippy::missing_fields_in_debug)]
impl std::fmt::Debug for OpenAIConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAIConfig")
            .field("base_url", &self.base_url)
            .field("organization", &self.organization)
            .field("model_id", &self.model_id)
            .field("retry_policy", &self.retry_policy)
            // api_key deliberately omitted (T-03-01-01 mitigation).
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::OpenAIConfig;
    use secrecy::SecretString;

    fn sample_config() -> OpenAIConfig {
        OpenAIConfig::new(
            SecretString::from("sk-openai-deadbeef-cafe-1234567890".to_owned()),
            "gpt-5",
        )
    }

    #[test]
    fn new_applies_d03_defaults() {
        let c = sample_config();
        assert_eq!(c.base_url, "https://api.openai.com");
        assert_eq!(c.model_id, "gpt-5");
        assert!(c.organization.is_none());
    }

    #[test]
    fn debug_does_not_leak_api_key_material() {
        let c = sample_config();
        let s = format!("{c:?}");
        assert!(
            !s.contains("sk-openai-deadbeef"),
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
        let c = sample_config();
        let s = format!("{c:?}");
        assert!(s.contains("base_url"), "{s}");
        assert!(s.contains("model_id"), "{s}");
        assert!(s.contains("gpt-5"), "{s}");
    }

    #[test]
    fn clone_preserves_all_config_fields() {
        let c = sample_config();
        let d = c.clone();
        assert_eq!(c.base_url, d.base_url);
        assert_eq!(c.model_id, d.model_id);
        assert_eq!(c.organization, d.organization);
    }

    #[test]
    fn organization_defaults_none() {
        let c = sample_config();
        assert!(c.organization.is_none());
    }
}
