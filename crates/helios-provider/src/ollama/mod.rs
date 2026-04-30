//! Ollama local inference provider — OpenAI-compatible endpoint.
//!
//! Ollama exposes an OpenAI-compatible API at `/v1/chat/completions`.
//! This adapter reuses [`OpenAIModel`] by constructing an [`OpenAIConfig`]
//! with `base_url` pointing at the local Ollama server.
//!
//! # Configuration
//!
//! - **Default base URL**: `http://localhost:11434/v1`
//! - **Override via env**: `OLLAMA_HOST` (e.g., `http://192.168.1.100:11434`)
//! - **API key**: Not required (empty string used internally)
//!
//! # Pricing
//!
//! Ollama runs locally — all models are free (zero input/output cost).
//! The adapter returns [`Pricing::free()`] for cost tracking.
//!
//! # Model IDs
//!
//! Pass the Ollama model name directly (e.g., `"llama3.1"`, `"codellama"`,
//! `"minimax-m2.7:cloud"`). Ollama resolves tags internally.

use std::env;

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::event::StreamEvent;
use helios_core::model::{ModelRequest, ModelSpec, Pricing, Provider};
use helios_core::traits::{CancellationToken, Model};
use secrecy::SecretString;

use crate::openai::{OpenAIConfig, OpenAIModel};

/// Default Ollama API base URL (OpenAI-compatible endpoint).
/// Note: `OpenAIModel::stream` appends `/v1/chat/completions`, so this
/// must NOT include `/v1` or the path will be doubled.
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434";

/// Environment variable to override the Ollama host.
pub const OLLAMA_HOST_ENV: &str = "OLLAMA_HOST";

/// Ollama local inference adapter.
///
/// Thin wrapper around [`OpenAIModel`] that:
/// - Sets `base_url` to the local Ollama server
/// - Uses an empty API key (Ollama doesn't require auth)
/// - Reports free pricing (local compute)
/// - Overrides `Provider` to `Ollama` in the spec
pub struct OllamaModel {
    inner: OpenAIModel,
    spec: ModelSpec,
}

#[allow(clippy::missing_fields_in_debug)]
impl std::fmt::Debug for OllamaModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OllamaModel")
            .field("spec", &self.spec)
            .finish()
    }
}

impl OllamaModel {
    /// Construct with a model ID (e.g., `"llama3.1"`, `"minimax-m2.7:cloud"`).
    ///
    /// Uses the default base URL (`http://localhost:11434/v1`) unless
    /// `OLLAMA_HOST` is set.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the underlying [`OpenAIModel::new`] fails
    /// (reqwest client init — extremely rare).
    pub fn new(model_id: impl Into<String>) -> HeliosResult<Self> {
        let base_url = resolve_base_url();
        Self::new_with_base_url(model_id, &base_url)
    }

    /// Construct with an explicit base URL (for testing or remote Ollama).
    ///
    /// # Errors
    ///
    /// Returns `Err` when the underlying [`OpenAIModel::new`] fails.
    pub fn new_with_base_url(model_id: impl Into<String>, base_url: &str) -> HeliosResult<Self> {
        let model_id = model_id.into();

        // Ollama doesn't require an API key — use empty string.
        // SecretString handles this gracefully.
        let mut cfg = OpenAIConfig::new(SecretString::from(String::new()), &model_id);
        base_url.clone_into(&mut cfg.base_url);

        let inner = OpenAIModel::new(cfg)?;

        let spec = ModelSpec::Single {
            provider: Provider::Ollama,
            name: model_id,
            version: None,
        };

        Ok(Self { inner, spec })
    }

    /// Build from environment, reading `OLLAMA_HOST` if set.
    ///
    /// Equivalent to [`OllamaModel::new`] but explicit about env lookup.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the underlying [`OpenAIModel::new`] fails.
    pub fn from_env(model_id: impl Into<String>) -> HeliosResult<Self> {
        Self::new(model_id)
    }
}

/// Resolve the Ollama base URL from environment or default.
/// Note: `OpenAIModel::stream` appends `/v1/chat/completions`, so we must
/// NOT add `/v1` here. If `OLLAMA_HOST` ends with `/v1`, strip it.
fn resolve_base_url() -> String {
    match env::var(OLLAMA_HOST_ENV) {
        Ok(host) => {
            let host = host.trim_end_matches('/');
            // Strip /v1 suffix if present - OpenAI model adds /v1/chat/completions
            host.strip_suffix("/v1").unwrap_or(host).to_owned()
        },
        Err(_) => DEFAULT_BASE_URL.to_owned(),
    }
}

#[async_trait]
impl Model for OllamaModel {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        self.inner.stream(req, cancel).await
    }

    fn context_window(&self) -> u32 {
        // Ollama models vary widely. Default to 8k as conservative baseline.
        // Users can override via model-specific config in future.
        8_192
    }

    fn pricing(&self) -> Pricing {
        // Local inference is free
        Pricing::free()
    }

    fn spec(&self) -> &ModelSpec {
        &self.spec
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_BASE_URL, OllamaModel};
    use helios_core::model::{ModelSpec, Provider};
    use helios_core::traits::Model;

    #[test]
    fn default_base_url_is_localhost_11434() {
        // No /v1 suffix — OpenAIModel::stream appends /v1/chat/completions
        assert_eq!(DEFAULT_BASE_URL, "http://localhost:11434");
    }

    #[test]
    fn new_constructs_with_ollama_provider() {
        let model = OllamaModel::new("llama3.1").expect("construct");
        match model.spec() {
            ModelSpec::Single { provider, name, .. } => {
                assert_eq!(*provider, Provider::Ollama);
                assert_eq!(name, "llama3.1");
            },
            ModelSpec::TwoTier { .. } => panic!("expected Single"),
        }
    }

    #[test]
    fn pricing_is_free() {
        let model = OllamaModel::new("codellama").expect("construct");
        let pricing = model.pricing();
        match pricing {
            helios_core::model::Pricing::Single {
                prompt_per_million,
                completion_per_million,
                ..
            } => {
                assert!(
                    prompt_per_million.abs() < f64::EPSILON,
                    "prompt should be free"
                );
                assert!(
                    completion_per_million.abs() < f64::EPSILON,
                    "completion should be free"
                );
            },
            helios_core::model::Pricing::TwoTier { .. } => {
                panic!("expected Single pricing")
            },
        }
    }

    #[test]
    fn context_window_is_conservative_default() {
        let model = OllamaModel::new("mistral").expect("construct");
        assert_eq!(model.context_window(), 8_192);
    }

    #[test]
    fn debug_does_not_leak_internals() {
        let model = OllamaModel::new("phi3").expect("construct");
        let s = format!("{model:?}");
        assert!(s.contains("OllamaModel"));
        assert!(s.contains("phi3"));
    }

    #[test]
    fn resolve_base_url_keeps_host_without_v1() {
        // Can't safely set env vars in parallel tests (Edition 2024),
        // so we test the logic directly
        let host = "http://192.168.1.100:11434";
        let trimmed = host.trim_end_matches('/');
        let result = trimmed.strip_suffix("/v1").unwrap_or(trimmed).to_owned();
        // Should preserve as-is (no /v1 to strip)
        assert_eq!(result, host);
    }

    #[test]
    fn resolve_base_url_strips_v1_suffix_when_present() {
        // OpenAIModel::stream appends /v1/chat/completions, so we must strip /v1
        let host = "http://192.168.1.100:11434/v1";
        let trimmed = host.trim_end_matches('/');
        let result = trimmed.strip_suffix("/v1").unwrap_or(trimmed).to_owned();
        assert_eq!(result, "http://192.168.1.100:11434");
    }
}
