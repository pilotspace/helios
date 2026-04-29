#![allow(clippy::doc_markdown)]
//! `OpenRouter` provider — OpenAI-API-compatible, first-class for Phase 7
//! evidence runs (D-31, D-32).
//!
//! Reuses [`OpenAIModel`] by constructing an [`OpenAIConfig`] whose
//! `base_url` points at OpenRouter's endpoint and whose `extra_headers`
//! carry the two OpenRouter identification headers (`HTTP-Referer`,
//! `X-Title`). OpenRouter exposes the same `POST /v1/chat/completions`
//! shape as OpenAI, so the streaming + SSE + tool-translate layers all
//! flow through the existing adapter unchanged.
//!
//! # Error posture (D-04)
//!
//! Missing `OPENROUTER_API_KEY` env var surfaces as a shaped
//! [`HeliosError::Model`] via
//! [`crate::error::shape_error`]`("openrouter", "missing_api_key", ...)` —
//! no new typed-error taxonomy (plan-check B-03 resolution).
//!
//! # Pricing (D-33)
//!
//! OpenRouter slugs ending `:free` short-circuit to zero-rate pricing via
//! [`crate::pricing::free_override`]; the sink consults it before falling
//! back to the standard `pricing::lookup` lookup. `OpenRouterModel` itself
//! does not re-implement pricing — it delegates to the inner `OpenAIModel`
//! whose `pricing()` consults `KNOWN_PRICING` (unknown slugs fall back to
//! `pricing::unknown()` and the sink overrides per-slug).

use std::env;

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::HeliosResult;
use helios_core::event::StreamEvent;
use helios_core::model::{ModelRequest, ModelSpec, Pricing};
use helios_core::traits::{CancellationToken, Model};
use reqwest::header::{HeaderName, HeaderValue};
use secrecy::SecretString;

use crate::error::shape_error;
use crate::openai::{OpenAIConfig, OpenAIModel};

/// OpenRouter's OpenAI-compatible Chat Completions endpoint.
pub const OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";

/// Default `HTTP-Referer` value — identifies the Helios project.
pub const DEFAULT_REFERER: &str = "https://github.com/tindang/helios";

/// Default `X-Title` value — human-readable Helios branding.
pub const DEFAULT_TITLE: &str = "Helios";

/// `OpenRouter` adapter. Thin wrapper around [`OpenAIModel`] that fixes
/// the base URL at OpenRouter's endpoint and injects the two OpenRouter
/// identification headers.
pub struct OpenRouterModel {
    inner: OpenAIModel,
}

impl std::fmt::Debug for OpenRouterModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenRouterModel")
            .field("inner", &self.inner)
            .finish()
    }
}

impl OpenRouterModel {
    /// Construct with an explicit `api_key` + `model_id` slug (e.g.
    /// `"google/gemma-4-26b-a4b-it:free"`). The inner `OpenAIModel` is
    /// constructed with `base_url = OPENROUTER_BASE_URL` and the two
    /// identification headers.
    ///
    /// # Errors
    ///
    /// Returns `Err` when the underlying [`OpenAIModel::new`] reports a
    /// `reqwest::Client` init failure (rustls initialization — extremely
    /// rare).
    pub fn new(api_key: SecretString, model_id: impl Into<String>) -> HeliosResult<Self> {
        Self::new_with_base_url(api_key, model_id, OPENROUTER_BASE_URL)
    }

    /// Construct with a caller-supplied `base_url`. `pub(crate)` so
    /// wiremock tests can point the adapter at a test server; production
    /// callers use [`OpenRouterModel::new`].
    pub(crate) fn new_with_base_url(
        api_key: SecretString,
        model_id: impl Into<String>,
        base_url: &str,
    ) -> HeliosResult<Self> {
        let mut cfg = OpenAIConfig::new(api_key, model_id);
        base_url.clone_into(&mut cfg.base_url);
        cfg = cfg
            .with_extra_header(
                HeaderName::from_static("http-referer"),
                HeaderValue::from_static(DEFAULT_REFERER),
            )
            .with_extra_header(
                HeaderName::from_static("x-title"),
                HeaderValue::from_static(DEFAULT_TITLE),
            );
        let inner = OpenAIModel::new(cfg)?;
        Ok(Self { inner })
    }

    /// Build from the `OPENROUTER_API_KEY` env var.
    ///
    /// # Errors
    ///
    /// Returns [`HeliosError::Model`](helios_core::error::HeliosError::Model)
    /// (via [`shape_error`] with code `missing_api_key`) when the env var is
    /// unset — no new typed-error taxonomy (plan-check B-03).
    pub fn from_env(model_id: impl Into<String>) -> HeliosResult<Self> {
        Self::from_env_with(|name| env::var(name), model_id)
    }

    /// Same as [`from_env`] but accepts an injected env-getter closure so
    /// unit tests can exercise the missing-key branch without mutating the
    /// real process env (Edition 2024 makes `env::remove_var` `unsafe`;
    /// this keeps `#![forbid(unsafe_code)]` intact).
    ///
    /// # Errors
    ///
    /// Same as [`from_env`].
    ///
    /// [`from_env`]: OpenRouterModel::from_env
    pub fn from_env_with<F, E>(getter: F, model_id: impl Into<String>) -> HeliosResult<Self>
    where
        F: Fn(&str) -> std::result::Result<String, E>,
    {
        let key = getter("OPENROUTER_API_KEY").map_err(|_| {
            shape_error("openrouter", "missing_api_key", "OPENROUTER_API_KEY unset")
        })?;
        Self::new(SecretString::from(key), model_id)
    }
}

#[async_trait]
impl Model for OpenRouterModel {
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
    use super::{DEFAULT_REFERER, DEFAULT_TITLE, OpenRouterModel};
    use helios_core::error::HeliosError;
    use secrecy::SecretString;
    use wiremock::matchers::{header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn missing_api_key_returns_shaped_model_error() {
        // Inject a getter that always reports the env var as missing — no
        // `env::remove_var` (`unsafe` under Edition 2024) needed.
        let err = OpenRouterModel::from_env_with(
            |_| {
                std::result::Result::<String, std::env::VarError>::Err(
                    std::env::VarError::NotPresent,
                )
            },
            "google/gemma-4-26b-a4b-it:free",
        )
        .expect_err("expected missing-key error");
        let HeliosError::Model(inner) = err else {
            panic!("expected HeliosError::Model, got {err:?}");
        };
        let s = inner.0;
        assert!(
            s.contains("provider=openrouter"),
            "missing provider prefix: {s}"
        );
        assert!(
            s.contains("code=missing_api_key"),
            "missing code prefix: {s}"
        );
    }

    #[test]
    fn from_env_with_success_constructs_model() {
        use helios_core::traits::Model;
        // Injected getter returns Ok with a fake key — proves the happy
        // path resolves even without OPENROUTER_API_KEY set in the process.
        let model = OpenRouterModel::from_env_with(
            |name| {
                assert_eq!(name, "OPENROUTER_API_KEY");
                Ok::<_, std::env::VarError>("sk-test-key".to_owned())
            },
            "google/gemma-4-26b-a4b-it:free",
        )
        .expect("model construction");
        // Spec is reachable and carries the slug.
        match model.spec() {
            helios_core::model::ModelSpec::Single { name, .. } => {
                assert_eq!(name, "google/gemma-4-26b-a4b-it:free");
            },
            helios_core::model::ModelSpec::TwoTier { .. } => {
                panic!("expected Single, got TwoTier")
            },
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn wraps_openai_with_referer_header() {
        use futures::StreamExt;
        use helios_core::model::{
            ContentBlock, Message, ModelRequest, ModelSpec, Phase, Provider, Role,
        };
        use helios_core::traits::{CancellationToken, Model};

        let server = MockServer::start().await;

        Mock::given(method("POST"))
            .and(path("/v1/chat/completions"))
            .and(header("http-referer", DEFAULT_REFERER))
            .and(header("x-title", DEFAULT_TITLE))
            .and(header("authorization", "Bearer sk-test"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/event-stream")
                    .set_body_string("data: [DONE]\n\n"),
            )
            .mount(&server)
            .await;

        let model = OpenRouterModel::new_with_base_url(
            SecretString::from("sk-test".to_owned()),
            "google/gemma-4-26b-a4b-it:free",
            &server.uri(),
        )
        .expect("construct");

        let req = ModelRequest {
            system: String::new(),
            messages: vec![Message {
                role: Role::User,
                content: vec![ContentBlock::Text { text: "hi".into() }],
            }],
            tools: vec![],
            model_spec: ModelSpec::Single {
                provider: Provider::Custom,
                name: "google/gemma-4-26b-a4b-it:free".into(),
                version: None,
            },
            phase: Phase::Act,
            max_tokens: Some(16),
        };

        // Drive the stream so the adapter actually issues the HTTP POST —
        // wiremock's matcher is what asserts the HTTP-Referer + X-Title
        // headers were present on the outbound request.
        let cancel = CancellationToken::new();
        let stream = model
            .stream(req, cancel)
            .await
            .expect("stream start must succeed");
        // Drain. [DONE] closes the channel cleanly.
        let _events: Vec<_> = stream.collect().await;
    }
}
