//! `OpenAICompatModel` — thin wrapper over [`OpenAIModel`] with a configurable
//! `base_url` for vLLM, LM Studio, llama.cpp, and any OpenAI-compatible
//! inference endpoint (T9, Phase 18).
//!
//! # Design
//!
//! Reuses [`OpenAIModel`] by constructing an [`OpenAIConfig`] with a custom
//! `base_url`. The streaming, SSE parsing, and tool-call translation layers
//! in the existing adapter flow through unchanged.
//!
//! # URL deduplication guard
//!
//! `base_url` must **not** end with `/v1`. The adapter appends
//! `/v1/chat/completions` itself — passing a URL that already ends with `/v1`
//! would produce `/v1/v1/chat/completions`. Construction fails with
//! [`CompatError::TrailingV1`] at startup rather than silently hitting a 404
//! at runtime.

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::event::StreamEvent;
use helios_core::model::{ModelRequest, ModelSpec, Pricing};
use helios_core::traits::{CancellationToken, Model};

use crate::openai::{OpenAIConfig, OpenAIModel};

/// Errors produced at `OpenAICompatModel` construction time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompatError {
    /// `base_url` ends with `/v1`, which would double the path segment.
    TrailingV1 {
        /// The offending URL.
        base_url: String,
    },
    /// The underlying HTTP client could not be built (reqwest/rustls init).
    ClientBuild(String),
}

impl std::fmt::Display for CompatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TrailingV1 { base_url } => write!(
                f,
                "base_url must not end with '/v1' (adapter appends it): {base_url}"
            ),
            Self::ClientBuild(msg) => write!(f, "HTTP client build failed: {msg}"),
        }
    }
}

impl std::error::Error for CompatError {}

/// OpenAI-compatible model adapter with configurable `base_url`.
///
/// Use this to connect Helios to vLLM, LM Studio, llama.cpp, or any other
/// server exposing the `POST /v1/chat/completions` interface.
pub struct OpenAICompatModel {
    inner: OpenAIModel,
}

impl std::fmt::Debug for OpenAICompatModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAICompatModel")
            .field("spec", self.inner.spec())
            .finish_non_exhaustive()
    }
}

impl OpenAICompatModel {
    /// Construct with a full [`OpenAIConfig`].
    ///
    /// The `base_url` in the config must not end with `/v1`.
    /// A trailing `/` is stripped silently.
    ///
    /// # Errors
    ///
    /// - [`CompatError::TrailingV1`] if `config.base_url` ends with `/v1`.
    /// - [`CompatError::ClientBuild`] if the underlying HTTP client fails to build.
    pub fn with_config(mut config: OpenAIConfig) -> Result<Self, CompatError> {
        // URL deduplication guard.
        if config.base_url.ends_with("/v1") {
            return Err(CompatError::TrailingV1 {
                base_url: config.base_url.clone(),
            });
        }

        // Strip trailing slash for consistency (adapter adds its own separator).
        if config.base_url.ends_with('/') {
            config.base_url.pop();
        }

        let inner =
            OpenAIModel::new(config).map_err(|e| CompatError::ClientBuild(e.to_string()))?;

        Ok(Self { inner })
    }
}

#[async_trait]
impl Model for OpenAICompatModel {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        self.inner.stream(req, cancel).await
    }

    fn context_window(&self) -> u32 {
        self.inner.context_window()
    }

    fn pricing(&self) -> Pricing {
        self.inner.pricing()
    }

    fn spec(&self) -> &ModelSpec {
        self.inner.spec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::openai::OpenAIConfig;
    use secrecy::SecretString;

    fn dummy_config(base_url: &str) -> OpenAIConfig {
        OpenAIConfig {
            base_url: base_url.to_string(),
            ..OpenAIConfig::new(SecretString::from("test-key"), "test-model")
        }
    }

    // T9 Test 1: Valid base_url builds successfully
    #[test]
    fn compat_model_builds_with_valid_base_url() {
        let config = dummy_config("http://localhost:8000");
        let result = OpenAICompatModel::with_config(config);
        assert!(result.is_ok(), "valid base_url must build: {result:?}");
    }

    // T9 Test 2: base_url ending with /v1 is rejected at construction time
    #[test]
    fn compat_model_rejects_trailing_v1_in_url() {
        let config = dummy_config("http://localhost:8000/v1");
        let err =
            OpenAICompatModel::with_config(config).expect_err("trailing /v1 must be rejected");

        assert!(
            matches!(err, CompatError::TrailingV1 { .. }),
            "expected TrailingV1 error, got: {err:?}"
        );
        assert!(
            err.to_string().contains("/v1"),
            "error must mention /v1: {err}"
        );
    }

    // T9 Test 3: Trailing slash is stripped silently
    #[test]
    fn compat_model_strips_trailing_slash() {
        let config = dummy_config("http://localhost:8000/");
        let result = OpenAICompatModel::with_config(config);
        assert!(
            result.is_ok(),
            "trailing slash must be stripped silently: {result:?}"
        );
    }

    // T9 Test 4: spec() delegates to inner OpenAIModel with correct model_id
    #[test]
    fn compat_model_spec_delegates_to_inner() {
        let config = dummy_config("http://localhost:9000");
        let model = OpenAICompatModel::with_config(config).expect("builds ok");
        let spec = model.spec();
        assert!(
            format!("{spec:?}").contains("test-model"),
            "spec must reference model_id: {spec:?}"
        );
    }
}
