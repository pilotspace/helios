//! Provider → factory lookup (CONTEXT.md D-07).
//!
//! **TDD RED stub — impl not yet populated.** The stub types compile so the
//! test suite can reference them, but every method surfaces a
//! `"RED: GREEN phase populates"` error. The following `feat` commit
//! populates the impl driven by the concrete failures.
//!
//! Factory closure returns `HeliosResult` so missing API key / unknown
//! model / bad config surfaces at registry-build time (before any model
//! call), not mid-stream. Plan 03-04 adds `build_two_tier()`.

use std::collections::HashMap;
use std::sync::Arc;

use helios_core::{
    error::{HeliosError, HeliosResult, ModelError},
    model::{ModelSpec, Provider},
    traits::Model,
};
use secrecy::SecretString;

/// Closure-factory surface. Takes a `&ModelSpec` (so the factory sees the
/// model name / version the caller wants), returns an `Arc<dyn Model>` or
/// a typed error.
pub type ProviderFactory =
    dyn Fn(&ModelSpec) -> HeliosResult<Arc<dyn Model>> + Send + Sync + 'static;

/// Factory registry. Multi-tenant-safe: clone-via-`Arc` at the factory level.
///
/// # RED stub
///
/// Task 3 RED phase — `build()` always errors with a "GREEN populates"
/// message so the 6 behavior tests fail. GREEN replaces with the real
/// `HashMap<Provider, Arc<ProviderFactory>>` + routing.
pub struct ProviderRegistry {
    #[allow(dead_code)]
    factories: HashMap<Provider, Arc<ProviderFactory>>,
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::new()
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

    /// Pre-populate with Anthropic + `OpenAI` + Mock factories. RED stub.
    #[must_use]
    pub fn with_defaults(_anthropic_key: SecretString, _openai_key: Option<SecretString>) -> Self {
        // RED — identical to `new()`. GREEN populates.
        Self::new()
    }

    /// Register (or replace) a factory for `provider`. RED stub.
    #[allow(clippy::missing_const_for_fn)]
    #[allow(clippy::needless_pass_by_value)]
    #[allow(clippy::unused_self)]
    pub fn register<F>(&mut self, _provider: Provider, _factory: F)
    where
        F: Fn(&ModelSpec) -> HeliosResult<Arc<dyn Model>> + Send + Sync + 'static,
    {
        // RED — no-op. GREEN populates.
    }

    /// Build a single model from its spec. RED stub.
    ///
    /// # Errors
    ///
    /// Always returns `HeliosError::Model` in RED phase. GREEN returns the
    /// factory's result (or a `not_registered` error for unregistered
    /// providers, or an `invalid_spec` error for `TwoTier` specs).
    #[allow(clippy::unused_self)]
    pub fn build(&self, _spec: &ModelSpec) -> HeliosResult<Arc<dyn Model>> {
        Err(HeliosError::Model(ModelError(
            "RED: ProviderRegistry::build — GREEN phase populates".into(),
        )))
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
