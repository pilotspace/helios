//! Provider → factory lookup (CONTEXT.md D-07).
//!
//! Factory closure returns `HeliosResult` so missing API key / unknown
//! model / bad config surfaces at registry-build time (before any model
//! call), not mid-stream. Plan 03-04 adds `build_two_tier()`.
//!
//! # Anthropic / `OpenAI` factories in Plan 03-01
//!
//! The real `AnthropicModel::new()` / `OpenAIModel::new()` constructors
//! land in Plans 03-02 and 03-03. Until then, `with_defaults()`
//! registers stub factories that error with `code=not_implemented` —
//! the keys are captured (via `Arc<SecretString>`, since `SecretString`
//! is not `Clone` in secrecy 0.10) so Plans 03-02/03-03 only need to
//! replace the closure bodies without editing construction order.

use std::collections::HashMap;
use std::sync::Arc;

use helios_core::{
    error::HeliosResult,
    model::{ModelSpec, Provider},
    traits::Model,
};
use secrecy::SecretString;

use crate::error::shape_error;
use crate::mock::MockModel;

/// Closure-factory surface. Takes a `&ModelSpec` (so the factory sees the
/// model name / version the caller wants), returns an `Arc<dyn Model>` or
/// a typed error.
pub type ProviderFactory =
    dyn Fn(&ModelSpec) -> HeliosResult<Arc<dyn Model>> + Send + Sync + 'static;

/// Factory registry. Multi-tenant-safe: clone-via-`Arc` at the factory level.
pub struct ProviderRegistry {
    factories: HashMap<Provider, Arc<ProviderFactory>>,
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Map a [`Provider`] enum to the lowercase wire name used in
/// [`shape_error`]'s `provider=` prefix. Stays inside the crate so no
/// extra public surface leaks through.
const fn provider_wire_name(p: Provider) -> &'static str {
    match p {
        Provider::Anthropic => "anthropic",
        Provider::OpenAI => "openai",
        Provider::Mock => "mock",
        Provider::Custom => "custom",
    }
}

impl ProviderRegistry {
    /// Empty registry — callers `register()` manually.
    #[must_use]
    pub fn new() -> Self {
        Self {
            factories: HashMap::new(),
        }
    }

    /// Pre-populate with Anthropic + `OpenAI` + Mock factories.
    ///
    /// - Mock is always registered (backs [`MockModel`]).
    /// - Anthropic is registered with a `not_implemented` stub factory
    ///   (Plan 03-02 replaces the closure body with `AnthropicModel::new`).
    /// - `OpenAI` is registered only when `openai_key` is `Some` with the
    ///   same `not_implemented` stub (Plan 03-03 replaces the body).
    ///
    /// API keys are wrapped in `Arc<SecretString>` because
    /// `secrecy::SecretString = SecretBox<str>` has no `Clone` impl in
    /// secrecy 0.10 — `Arc::clone` inside the closure body gives each
    /// `build()` call a cheap view without copying the secret material.
    #[must_use]
    pub fn with_defaults(anthropic_key: SecretString, openai_key: Option<SecretString>) -> Self {
        let mut r = Self::new();
        // Mock — always available, no credentials needed.
        r.register(Provider::Mock, |_spec| {
            Ok(Arc::new(MockModel::builder().build()) as Arc<dyn Model>)
        });
        // Anthropic — stub factory until Plan 03-02.
        let ak: Arc<SecretString> = Arc::new(anthropic_key);
        r.register(Provider::Anthropic, move |spec| {
            // Keep the key captured so Plan 03-02 only needs to replace
            // the body with `AnthropicModel::new(AnthropicConfig::new((*ak).clone_secret(), ...))`.
            let _key = Arc::clone(&ak);
            Err(shape_error(
                "anthropic",
                "not_implemented",
                format!("AnthropicModel::new pending Plan 03-02 (spec={spec:?})"),
            ))
        });
        // OpenAI — only if key provided; stub factory until Plan 03-03.
        if let Some(ok) = openai_key {
            let ok: Arc<SecretString> = Arc::new(ok);
            r.register(Provider::OpenAI, move |spec| {
                let _key = Arc::clone(&ok);
                Err(shape_error(
                    "openai",
                    "not_implemented",
                    format!("OpenAIModel::new pending Plan 03-03 (spec={spec:?})"),
                ))
            });
        }
        r
    }

    /// Register (or replace) a factory for `provider`.
    pub fn register<F>(&mut self, provider: Provider, factory: F)
    where
        F: Fn(&ModelSpec) -> HeliosResult<Arc<dyn Model>> + Send + Sync + 'static,
    {
        self.factories.insert(provider, Arc::new(factory));
    }

    /// Build a single model from its spec.
    ///
    /// # Errors
    ///
    /// - `HeliosError::Model` with `code=not_registered` if the provider
    ///   has no registered factory.
    /// - Bubbles the factory's own error (e.g. `not_implemented` for the
    ///   Plan 03-01 stubs, `no_api_key` for a custom factory, etc.)
    ///   verbatim.
    /// - `HeliosError::Model` with `code=invalid_spec` if the spec is
    ///   `TwoTier` — Plan 03-04 lands a `build_two_tier()` method; this
    ///   method refuses `TwoTier` explicitly rather than routing silently
    ///   to the planner tier.
    pub fn build(&self, spec: &ModelSpec) -> HeliosResult<Arc<dyn Model>> {
        match spec {
            ModelSpec::Single { provider, .. } => {
                let factory = self.factories.get(provider).ok_or_else(|| {
                    shape_error(
                        provider_wire_name(*provider),
                        "not_registered",
                        format!("no factory for provider {provider:?}"),
                    )
                })?;
                factory(spec)
            },
            ModelSpec::TwoTier { .. } => Err(shape_error(
                "registry",
                "invalid_spec",
                "TwoTier spec — use build_two_tier (Plan 03-04 landing)",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ProviderRegistry;
    use crate::error::shape_error;
    use crate::mock::MockModel;
    use helios_core::{
        error::HeliosError,
        model::{ModelSpec, Provider},
        traits::Model,
    };
    use secrecy::SecretString;
    use std::sync::Arc;

    fn anth_spec(name: &str) -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Anthropic,
            name: name.into(),
            version: None,
        }
    }

    fn oai_spec(name: &str) -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::OpenAI,
            name: name.into(),
            version: None,
        }
    }

    fn mock_spec() -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Mock,
            name: "mock".into(),
            version: None,
        }
    }

    fn two_tier_spec() -> ModelSpec {
        ModelSpec::TwoTier {
            planner: Box::new(anth_spec("claude-opus-4-7")),
            executor: Box::new(anth_spec("claude-haiku-4-5-20251001")),
        }
    }

    fn fake_anthropic_key() -> SecretString {
        SecretString::from("sk-ant-test-placeholder".to_owned())
    }

    fn fake_openai_key() -> SecretString {
        SecretString::from("sk-openai-test-placeholder".to_owned())
    }

    #[test]
    fn test_01_new_creates_empty_registry_build_errors_not_registered() {
        let r = ProviderRegistry::new();
        let res = r.build(&anth_spec("claude-opus-4-7"));
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(
                    e.0.contains("provider=anthropic"),
                    "missing provider= prefix: {}",
                    e.0
                );
                assert!(
                    e.0.contains("not_registered"),
                    "missing not_registered code: {}",
                    e.0
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("empty registry must refuse to build any provider"),
        }
    }

    #[test]
    fn test_02_with_defaults_registers_mock_always_anthropic_if_key_openai_iff_some() {
        // anthropic_key supplied, openai_key = None
        let r = ProviderRegistry::with_defaults(fake_anthropic_key(), None);
        // Mock: always registered → builds successfully.
        assert!(r.build(&mock_spec()).is_ok(), "Mock factory missing");
        // Anthropic: registered (stub factory bubbles 'not_implemented').
        let anth_res = r.build(&anth_spec("claude-opus-4-7"));
        match anth_res {
            Err(HeliosError::Model(e)) => {
                assert!(
                    e.0.contains("provider=anthropic"),
                    "must include anthropic provider prefix: {}",
                    e.0
                );
                assert!(
                    e.0.contains("not_implemented"),
                    "Plan 03-01 stub must signal not_implemented: {}",
                    e.0
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("expected anthropic stub error (not_implemented), got Ok(model)"),
        }
        // OpenAI: NOT registered (no key).
        let oai_res = r.build(&oai_spec("gpt-5"));
        match oai_res {
            Err(HeliosError::Model(e)) => {
                assert!(
                    e.0.contains("provider=openai"),
                    "must include openai provider prefix: {}",
                    e.0
                );
                assert!(
                    e.0.contains("not_registered"),
                    "openai without key must error not_registered: {}",
                    e.0
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("expected openai not_registered error, got Ok(model)"),
        }
    }

    #[test]
    fn test_03_register_custom_provider_builds_successfully() {
        let mut r = ProviderRegistry::new();
        r.register(Provider::Custom, |_spec| {
            Ok(Arc::new(MockModel::builder().build()) as Arc<dyn Model>)
        });
        let spec = ModelSpec::Single {
            provider: Provider::Custom,
            name: "bedrock".into(),
            version: None,
        };
        let res = r.build(&spec);
        assert!(
            res.is_ok(),
            "custom provider factory must build OK: err={:?}",
            res.err()
        );
    }

    #[test]
    fn test_04_two_tier_spec_routing_explicit_error() {
        let r = ProviderRegistry::with_defaults(fake_anthropic_key(), Some(fake_openai_key()));
        let res = r.build(&two_tier_spec());
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(
                    e.0.contains("TwoTier") || e.0.contains("two_tier"),
                    "must mention TwoTier: {}",
                    e.0
                );
                assert!(
                    e.0.contains("build_two_tier"),
                    "must forward-reference build_two_tier (Plan 03-04 hook): {}",
                    e.0
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("TwoTier spec must error in Plan 03-01 (Plan 03-04 hooks routing)"),
        }
    }

    #[test]
    fn test_05_factory_errors_bubble_verbatim() {
        let mut r = ProviderRegistry::new();
        r.register(Provider::Anthropic, |_spec| {
            Err(shape_error("anthropic", "no_api_key", "custom-factory-msg"))
        });
        let res = r.build(&anth_spec("claude-opus-4-7"));
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(e.0.contains("no_api_key"), "factory code missing: {}", e.0);
                assert!(
                    e.0.contains("custom-factory-msg"),
                    "factory message missing: {}",
                    e.0
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("factory error must bubble verbatim, got Ok(model)"),
        }
    }

    #[tokio::test]
    async fn test_06_mock_factory_produces_model_that_streams_noscriptedresponse_when_empty() {
        use helios_core::{model::Phase, traits::CancellationToken};
        let r = ProviderRegistry::with_defaults(fake_anthropic_key(), None);
        let model = r.build(&mock_spec()).expect("mock factory must build");
        // Default MockModel has no scripted turns → stream must error NoScriptedResponse.
        let req = helios_core::model::ModelRequest {
            system: String::new(),
            messages: vec![],
            tools: vec![],
            model_spec: mock_spec(),
            phase: Phase::Act,
            max_tokens: None,
        };
        let res = model.stream(req, CancellationToken::new()).await;
        match res {
            Err(HeliosError::Model(e)) => {
                assert!(
                    e.0.contains("NoScriptedResponse"),
                    "mock factory default must be empty-script: {}",
                    e.0
                );
            },
            Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
            Ok(_) => panic!("default mock factory must stream NoScriptedResponse"),
        }
    }
}
