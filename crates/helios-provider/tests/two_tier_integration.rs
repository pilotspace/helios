//! Plan 03-04 — `TwoTierModel` + `ProviderRegistry::build_two_tier`
//! cross-component integration tests.
//!
//! All tests run offline. `wiremock::MockServer` replays hand-authored SSE
//! fixtures for the heterogeneous Anthropic + `OpenAI` composition test; the
//! other tests use `MockModel` for deterministic routing assertions.
//!
//! # Coverage matrix (≥6 required by plan; ships 8)
//!
//! | # | Test | Invariant |
//! |---|------|-----------|
//! | 1 | `test_registry_build_two_tier_opus_haiku_spec` | PROV-05 literal via registry: `build_two_tier` returns `TwoTierModel` whose `.spec()` is `ModelSpec::TwoTier { claude-opus-4-7, claude-haiku-4-5-20251001 }`. |
//! | 2 | `test_heterogeneous_arc_dyn_model_pair_routes_per_phase` | D-05 heterogeneous case: Anthropic planner + `OpenAI` executor. Wiremock dual-mount; Plan hits Anthropic only; Act hits `OpenAI` only. |
//! | 3 | `test_mockmodel_pair_via_registry_dispatch_per_phase` | MockModel pair via `build_two_tier`: dispatch plumbing works end-to-end. |
//! | 4 | `test_build_two_tier_rejects_unknown_provider` | Unregistered provider spec bubbles `not_registered`. |
//! | 5 | `test_build_two_tier_rejects_nested_two_tier_in_executor_slot` | Nested `ModelSpec::TwoTier` in executor slot → `invalid_spec`. |
//! | 6 | `test_default_pair_pricing_is_two_tier_with_real_rates` | D-05 composite `Pricing::TwoTier` with Plan 03-01 `KNOWN_PRICING` entries. |
//! | 7 | `test_default_pair_context_window_is_min_of_real_adapters` | D-05: `context_window()` min-rule against real Anthropic adapters (both 200k → 200k). |
//! | 8 | `test_default_pair_spec_survives_serde_roundtrip` | Composite spec JSON roundtrip on real adapter pair (Plan 03-00 tagged wire). |

#![allow(clippy::too_many_lines, clippy::doc_markdown)]

use std::sync::Arc;

use futures::StreamExt;
use helios_core::{
    error::HeliosError,
    model::{ContentBlock, Message, ModelRequest, ModelSpec, Phase, Pricing, Provider, Role},
    traits::{CancellationToken, Model},
};
use helios_provider::{
    AnthropicConfig, AnthropicModel, CacheControlPolicy, MockModel, OpenAIConfig, OpenAIModel,
    ProviderRegistry, RetryPolicy, TwoTierModel,
};
use secrecy::SecretString;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

// ---- Fixtures --------------------------------------------------------------

const ANTHROPIC_HAPPY: &str = include_str!("fixtures/anthropic/happy_text.sse");
const OPENAI_HAPPY: &str = include_str!("fixtures/openai/happy_text.sse");

// ---- Helpers ---------------------------------------------------------------

fn request_with_phase(phase: Phase) -> ModelRequest {
    ModelRequest {
        system: String::new(),
        messages: vec![Message {
            role: Role::User,
            content: vec![ContentBlock::Text { text: "hi".into() }],
        }],
        tools: vec![],
        model_spec: ModelSpec::Single {
            provider: Provider::Mock,
            name: "mock".into(),
            version: None,
        },
        phase,
        max_tokens: None,
    }
}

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

fn mock_spec(name: &str) -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Mock,
        name: name.into(),
        version: None,
    }
}

/// Fast-retry override — keeps wiremock tests under 1s.
fn fast_retry() -> RetryPolicy {
    RetryPolicy {
        max_attempts: 2,
        initial_interval: std::time::Duration::from_millis(10),
        max_interval: std::time::Duration::from_millis(50),
        multiplier: 2.0,
        randomization_factor: 0.0,
    }
}

// ---- Tests -----------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
async fn test_registry_build_two_tier_opus_haiku_spec() {
    // Plan 03-04 Behavior 1 — PROV-05 literal through the registry path.
    // `ProviderRegistry::with_defaults` ships the real Anthropic factory
    // (Plan 03-02). `build_two_tier` must wire both tiers into a
    // `TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>` whose `spec()` is
    // the composite `ModelSpec::TwoTier` with opus + haiku names.
    let registry = ProviderRegistry::with_defaults(SecretString::from("test-key".to_owned()), None);
    let tt = registry
        .build_two_tier(
            &anth_spec("claude-opus-4-7"),
            &anth_spec("claude-haiku-4-5-20251001"),
        )
        .expect("build_two_tier must succeed with real Anthropic factory");

    match tt.spec() {
        ModelSpec::TwoTier { planner, executor } => {
            match planner.as_ref() {
                ModelSpec::Single { provider, name, .. } => {
                    assert_eq!(*provider, Provider::Anthropic);
                    assert_eq!(name, "claude-opus-4-7");
                },
                ModelSpec::TwoTier { .. } => {
                    panic!("planner must be Single, got nested TwoTier")
                },
            }
            match executor.as_ref() {
                ModelSpec::Single { provider, name, .. } => {
                    assert_eq!(*provider, Provider::Anthropic);
                    assert_eq!(name, "claude-haiku-4-5-20251001");
                },
                ModelSpec::TwoTier { .. } => {
                    panic!("executor must be Single, got nested TwoTier")
                },
            }
        },
        ModelSpec::Single { .. } => panic!("composite spec must be TwoTier"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_heterogeneous_arc_dyn_model_pair_routes_per_phase() {
    // Plan 03-04 Behavior 2 — D-05 heterogeneous case.
    // Anthropic planner + `OpenAI` executor via dual wiremock. The
    // `.expect(N)` count on each Mock verifies at Drop that exactly N
    // requests hit that server. Plan phase must hit Anthropic once,
    // zero OpenAI; Act phase must hit OpenAI once, Anthropic total
    // still 1.
    let anthropic_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(ANTHROPIC_HAPPY.to_owned(), "text/event-stream"),
        )
        .expect(1)
        .mount(&anthropic_server)
        .await;

    let openai_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(OPENAI_HAPPY.to_owned(), "text/event-stream"),
        )
        .expect(1)
        .mount(&openai_server)
        .await;

    // Register with overridden base URLs. `SecretString` cannot `Clone`
    // under secrecy 0.10, so each factory closure materializes a fresh
    // `SecretString` from a literal `to_owned()` per call — trivial for
    // test keys, sidesteps Arc<SecretString> plumbing.
    let a_base = anthropic_server.uri();
    let o_base = openai_server.uri();
    let mut registry = ProviderRegistry::new();
    registry.register(Provider::Anthropic, move |spec| {
        let model_id = match spec {
            ModelSpec::Single { name, .. } => name.clone(),
            ModelSpec::TwoTier { .. } => unreachable!("planner spec is Single"),
        };
        let config = AnthropicConfig {
            base_url: a_base.clone(),
            api_key: SecretString::from("a-key".to_owned()),
            api_version: "2023-06-01",
            beta_headers: vec![],
            cache_control: CacheControlPolicy::OnSystemAndTools,
            model_id,
            retry_policy: fast_retry(),
        };
        Ok(Arc::new(AnthropicModel::new(config)?) as Arc<dyn Model>)
    });
    registry.register(Provider::OpenAI, move |spec| {
        let model_id = match spec {
            ModelSpec::Single { name, .. } => name.clone(),
            ModelSpec::TwoTier { .. } => unreachable!("executor spec is Single"),
        };
        let config = OpenAIConfig {
            base_url: o_base.clone(),
            api_key: SecretString::from("o-key".to_owned()),
            organization: None,
            model_id,
            retry_policy: fast_retry(),
            extra_headers: Vec::new(),
        };
        Ok(Arc::new(OpenAIModel::new(config)?) as Arc<dyn Model>)
    });

    let tt = registry
        .build_two_tier(&anth_spec("claude-opus-4-7"), &oai_spec("gpt-5"))
        .expect("heterogeneous build_two_tier");

    // Plan phase → planner (Anthropic mock).
    let mut s = tt
        .stream(request_with_phase(Phase::Plan), CancellationToken::new())
        .await
        .expect("plan stream opens");
    while s.next().await.is_some() {}
    drop(s);

    // Act phase → executor (OpenAI mock).
    let mut s = tt
        .stream(request_with_phase(Phase::Act), CancellationToken::new())
        .await
        .expect("act stream opens");
    while s.next().await.is_some() {}
    drop(s);

    // Wiremock `.expect(1)` assertions verify at server Drop:
    //   anthropic_server: exactly 1 POST /v1/messages
    //   openai_server:    exactly 1 POST /v1/chat/completions
}

#[tokio::test(flavor = "multi_thread")]
async fn test_mockmodel_pair_via_registry_dispatch_per_phase() {
    // Plan 03-04 Behavior 3 — MockModel pair via build_two_tier.
    // Each `build()` call invokes the factory, so planner and executor
    // become DIFFERENT MockModel instances (the factory constructs fresh
    // per call). Give each a 3-turn script so neither runs dry under
    // Plan + Act + Reflect dispatch.
    let mut registry = ProviderRegistry::new();
    registry.register(Provider::Mock, |_spec| {
        Ok(Arc::new(
            MockModel::builder()
                .push_text_turn("a")
                .push_text_turn("b")
                .push_text_turn("c")
                .build(),
        ) as Arc<dyn Model>)
    });
    let spec = mock_spec("mock");
    let tt = registry
        .build_two_tier(&spec, &spec)
        .expect("mock build_two_tier");

    // Plan + Reflect → planner (2 calls); Act → executor (1 call).
    let _ = tt
        .stream(request_with_phase(Phase::Plan), CancellationToken::new())
        .await
        .expect("plan dispatch");
    let _ = tt
        .stream(request_with_phase(Phase::Act), CancellationToken::new())
        .await
        .expect("act dispatch");
    let _ = tt
        .stream(request_with_phase(Phase::Reflect), CancellationToken::new())
        .await
        .expect("reflect dispatch");
    // Dispatch mechanically worked — no panics, no errors. Per-tier
    // call-count assertions already covered in co-located unit tests
    // (`test_two_tier_dispatches_to_correct_model`).
}

#[test]
fn test_build_two_tier_rejects_unknown_provider() {
    // Plan 03-04 Behavior 4-variant — planner spec maps to a provider
    // with no registered factory. `build(planner)?` returns
    // `provider=openai code=not_registered`; `build_two_tier` bubbles it
    // verbatim without invoking the executor factory.
    let registry = ProviderRegistry::new(); // empty — no factories.
    let res = registry.build_two_tier(&oai_spec("gpt-5"), &anth_spec("claude-opus-4-7"));
    match res {
        Err(HeliosError::Model(e)) => {
            assert!(
                e.0.contains("provider=openai"),
                "must route through openai: {}",
                e.0
            );
            assert!(
                e.0.contains("not_registered"),
                "must report not_registered: {}",
                e.0
            );
        },
        Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
        Ok(_) => panic!("empty registry must refuse build_two_tier"),
    }
}

#[test]
fn test_build_two_tier_rejects_nested_two_tier_in_executor_slot() {
    // Plan 03-04 Behavior 6 — nested `ModelSpec::TwoTier` must route
    // through `build()` which rejects it with `invalid_spec`. Covers the
    // executor-slot variant; planner-slot variant covered in registry
    // unit tests.
    let registry = ProviderRegistry::with_defaults(
        SecretString::from("test-key".to_owned()),
        Some(SecretString::from("test-openai".to_owned())),
    );
    let nested = ModelSpec::TwoTier {
        planner: Box::new(anth_spec("claude-opus-4-7")),
        executor: Box::new(anth_spec("claude-haiku-4-5-20251001")),
    };
    let res = registry.build_two_tier(&anth_spec("claude-opus-4-7"), &nested);
    match res {
        Err(HeliosError::Model(e)) => {
            assert!(
                e.0.contains("invalid_spec") || e.0.contains("TwoTier"),
                "nested TwoTier in executor slot must be rejected: {}",
                e.0
            );
        },
        Err(e) => panic!("expected HeliosError::Model, got {e:?}"),
        Ok(_) => panic!("nested TwoTier in executor slot must fail"),
    }
}

#[test]
fn test_default_pair_pricing_is_two_tier_with_real_rates() {
    // Plan 03-04 Behavior 7 — D-05 composite pricing, using the real
    // `TwoTierModel::default_pair` which hydrates rates from
    // `KNOWN_PRICING` (Plan 03-01) via `AnthropicModel::new`.
    let tt = TwoTierModel::default_pair(SecretString::from("test-key".to_owned()))
        .expect("default_pair");
    match tt.pricing() {
        Pricing::TwoTier { planner, executor } => {
            match *planner {
                Pricing::Single {
                    prompt_per_million,
                    completion_per_million,
                    ..
                } => {
                    assert!(
                        prompt_per_million > 0.0 && completion_per_million > 0.0,
                        "opus rates from KNOWN_PRICING must be non-zero: \
                         prompt={prompt_per_million} completion={completion_per_million}"
                    );
                },
                Pricing::TwoTier { .. } => panic!("planner pricing must be Single"),
            }
            match *executor {
                Pricing::Single {
                    prompt_per_million,
                    completion_per_million,
                    ..
                } => {
                    assert!(
                        prompt_per_million > 0.0 && completion_per_million > 0.0,
                        "haiku rates from KNOWN_PRICING must be non-zero: \
                         prompt={prompt_per_million} completion={completion_per_million}"
                    );
                },
                Pricing::TwoTier { .. } => panic!("executor pricing must be Single"),
            }
        },
        Pricing::Single { .. } => panic!("default_pair pricing must be TwoTier"),
    }
}

#[test]
fn test_default_pair_context_window_is_min_of_real_adapters() {
    // Plan 03-04 Behavior 8 — D-05 min-rule with real adapters.
    // Both opus-4-7 and haiku-4-5-20251001 advertise 200_000 in
    // `context_window_for` (anthropic/mod.rs), so min == 200_000.
    let tt = TwoTierModel::default_pair(SecretString::from("test-key".to_owned()))
        .expect("default_pair");
    assert_eq!(
        tt.context_window(),
        200_000,
        "claude-4 family opus + haiku both 200k → min 200k"
    );
}

#[test]
fn test_default_pair_spec_survives_serde_roundtrip() {
    // Plan 03-04 Behavior extension — the composite `ModelSpec::TwoTier`
    // on a REAL adapter pair (not just MockModel) must serde-roundtrip
    // through the Plan 03-00 tagged wire without drift.
    let tt = TwoTierModel::default_pair(SecretString::from("test-key".to_owned()))
        .expect("default_pair");
    let j = serde_json::to_string(tt.spec()).expect("serialize composite spec");
    assert!(
        j.contains("\"kind\":\"two_tier\""),
        "tagged discriminator missing: {j}"
    );
    assert!(j.contains("claude-opus-4-7"), "{j}");
    assert!(j.contains("claude-haiku-4-5-20251001"), "{j}");
    let back: ModelSpec = serde_json::from_str(&j).expect("deserialize composite spec");
    assert_eq!(back, *tt.spec(), "serde roundtrip must preserve equality");
}
