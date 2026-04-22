//! `TwoTierModel<P: Model, E: Model>` — Helios's default orchestrator.
//!
//! Per Phase 3 03-CONTEXT.md D-05:
//!
//! - Stores planner + executor **by value** (NOT `Arc<P>`/`Arc<E>`) —
//!   callers wrap in `Arc` via the blanket `impl<M: Model + ?Sized> Model
//!   for Arc<M>` (co-located with the `Model` trait in `helios-core` due
//!   to the orphan rule) when heterogeneous composition is needed at the
//!   CLI-config boundary.
//! - Routes `ModelRequest.phase`: `Phase::Plan | Phase::Reflect → planner`,
//!   `Phase::Act → executor`.
//! - `context_window()` returns `min(planner, executor)` — hard lower
//!   bound so engine compaction sees the effective limit.
//! - `pricing()` returns the composite [`Pricing::TwoTier`] (Plan 03-00
//!   variant); `spec()` returns a reference to a memoized composite
//!   [`ModelSpec::TwoTier`]. Memoization is load-bearing because `spec()`
//!   returns `&ModelSpec` and we cannot build one on every call.
//! - [`TwoTierModel::default_pair`] constructs the PROV-05 default pair
//!   (`claude-opus-4-7` planner + `claude-haiku-4-5-20251001` executor,
//!   both Anthropic, sharing one API key).
//!
//! # Secrecy 0.10 `SecretString` note (`default_pair`)
//!
//! [`secrecy::SecretString`] is `SecretBox<str>` in secrecy 0.10, and
//! `str` is NOT a [`secrecy::CloneableSecret`] (only integer primitives
//! are). So `SecretString: !Clone`. `default_pair` wraps the incoming
//! key in `Arc<SecretString>` once and materializes two fresh
//! `SecretString`s (one per tier) via
//! `Arc::clone(..).expose_secret().to_owned()` + `SecretString::from`.
//! Same pattern as `ProviderRegistry::with_defaults` (`registry.rs`).

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::{
    error::HeliosResult,
    event::StreamEvent,
    model::{ModelRequest, ModelSpec, Phase, Pricing},
    traits::{CancellationToken, Model},
};
use secrecy::SecretString;

use crate::anthropic::{AnthropicConfig, AnthropicModel};

/// Two-tier planner + executor orchestrator.
///
/// Generic on `P: Model` (planner) and `E: Model` (executor) — stored
/// by value so the common case (`TwoTierModel<AnthropicModel,
/// AnthropicModel>`) monomorphizes and dispatches statically. The
/// heterogeneous case (`TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>`)
/// composes via the blanket `impl<M: Model + ?Sized> Model for Arc<M>`.
pub struct TwoTierModel<P: Model, E: Model> {
    planner: P,
    executor: E,
    /// Memoized composite spec. Built once at construction because
    /// `Model::spec()` returns `&ModelSpec` and we cannot return a
    /// reference to a temporary built on each call.
    composite_spec: ModelSpec,
    /// Memoized composite pricing. `Model::pricing()` returns by value,
    /// but composing a `Pricing::TwoTier` with two `Box<Pricing>`
    /// allocations on every hot-path call would be wasteful — cache once.
    composite_pricing: Pricing,
}

impl<P: Model, E: Model> TwoTierModel<P, E> {
    /// Construct from concrete planner + executor.
    ///
    /// Memoizes the composite `ModelSpec::TwoTier` + `Pricing::TwoTier`
    /// at construction so the hot `stream()` path takes no allocation
    /// for `spec()` / `pricing()` calls.
    pub fn new(planner: P, executor: E) -> Self {
        let composite_spec = ModelSpec::TwoTier {
            planner: Box::new(planner.spec().clone()),
            executor: Box::new(executor.spec().clone()),
        };
        let composite_pricing = Pricing::TwoTier {
            planner: Box::new(planner.pricing()),
            executor: Box::new(executor.pricing()),
        };
        Self {
            planner,
            executor,
            composite_spec,
            composite_pricing,
        }
    }

    /// Access the planner tier (test + reflection surface).
    #[must_use]
    pub fn planner(&self) -> &P {
        &self.planner
    }

    /// Access the executor tier (test + reflection surface).
    #[must_use]
    pub fn executor(&self) -> &E {
        &self.executor
    }
}

impl TwoTierModel<AnthropicModel, AnthropicModel> {
    /// PROV-05 default pair: `claude-opus-4-7` (planner) +
    /// `claude-haiku-4-5-20251001` (executor). Both tiers use the same
    /// Anthropic API key.
    ///
    /// # Errors
    ///
    /// Returns [`helios_core::error::HeliosError::Model`] if either
    /// `AnthropicModel::new` call fails (typically a TLS / client-build
    /// error — see Plan 03-02).
    ///
    /// # Secrecy pattern
    ///
    /// `SecretString = SecretBox<str>` in secrecy 0.10 and `str` is not
    /// a `CloneableSecret`, so `.clone()` would not compile. We wrap
    /// once in `Arc<SecretString>` and materialize a fresh
    /// `SecretString` per tier config via
    /// `Arc::clone(..).expose_secret().to_owned()` + `SecretString::from`.
    /// Each tier then owns its own Zeroize-on-drop key material.
    pub fn default_pair(anthropic_key: SecretString) -> HeliosResult<Self> {
        use secrecy::ExposeSecret;
        let ak: std::sync::Arc<SecretString> = std::sync::Arc::new(anthropic_key);
        let planner_key = SecretString::from(std::sync::Arc::clone(&ak).expose_secret().to_owned());
        let executor_key =
            SecretString::from(std::sync::Arc::clone(&ak).expose_secret().to_owned());
        let planner_cfg = AnthropicConfig::new(planner_key, "claude-opus-4-7");
        let executor_cfg = AnthropicConfig::new(executor_key, "claude-haiku-4-5-20251001");
        Ok(Self::new(
            AnthropicModel::new(planner_cfg)?,
            AnthropicModel::new(executor_cfg)?,
        ))
    }
}

#[async_trait]
impl<P: Model, E: Model> Model for TwoTierModel<P, E> {
    /// Route by phase: `Plan | Reflect → planner`, `Act → executor`.
    ///
    /// The match is exhaustive on [`Phase`]; future additions to the
    /// enum will trigger a compile error here — desired behavior, as
    /// routing decisions must be explicit.
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        match req.phase {
            Phase::Plan | Phase::Reflect => self.planner.stream(req, cancel).await,
            Phase::Act => self.executor.stream(req, cancel).await,
        }
    }

    /// Hard lower bound: `min(planner, executor)`. D-05.
    fn context_window(&self) -> u32 {
        self.planner
            .context_window()
            .min(self.executor.context_window())
    }

    /// Composite [`Pricing::TwoTier`] (Plan 03-00 variant). D-05.
    fn pricing(&self) -> Pricing {
        self.composite_pricing.clone()
    }

    /// Composite [`ModelSpec::TwoTier`] (Plan 03-00 variant), memoized. D-05.
    fn spec(&self) -> &ModelSpec {
        &self.composite_spec
    }
}

#[allow(clippy::missing_fields_in_debug)]
impl<P: Model + std::fmt::Debug, E: Model + std::fmt::Debug> std::fmt::Debug
    for TwoTierModel<P, E>
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Each tier's own Debug impl handles secret masking — e.g.
        // `AnthropicModel::Debug` delegates to `AnthropicConfig::Debug`
        // which omits `api_key` entirely. Composition is safe by
        // induction (T-03-04-02 mitigation).
        //
        // `composite_spec` + `composite_pricing` are deliberately
        // omitted — they are derived caches of `planner.spec()` and
        // `executor.spec()` / `.pricing()`, so printing them would
        // duplicate information already present under the tier fields.
        f.debug_struct("TwoTierModel")
            .field("planner", &self.planner)
            .field("executor", &self.executor)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::TwoTierModel;
    use crate::MockModel;
    use helios_core::{
        event::StreamEvent,
        model::{ContentBlock, Message, ModelRequest, ModelSpec, Phase, Pricing, Provider, Role},
        traits::{CancellationToken, Model},
    };
    use std::sync::Arc;

    fn request_with_phase(phase: Phase) -> ModelRequest {
        ModelRequest {
            system: String::new(),
            messages: vec![Message {
                role: Role::User,
                content: vec![ContentBlock::Text {
                    text: "test".into(),
                }],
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

    fn spec_single(name: &str) -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Mock,
            name: name.into(),
            version: None,
        }
    }

    fn pricing_single(prompt: f64, completion: f64) -> Pricing {
        Pricing::Single {
            prompt_per_million: prompt,
            completion_per_million: completion,
            cache_write_per_million: None,
            cache_read_per_million: None,
        }
    }

    /// PROV-05 literal — name required verbatim per ROADMAP SC-4.
    ///
    /// Builds two `MockModel`s with distinct scripts, asserts:
    /// - `Phase::Plan` → planner `call_count` goes 0 → 1.
    /// - `Phase::Act`  → executor `call_count` goes 0 → 1 (planner stays 1).
    /// - `Phase::Reflect` → planner `call_count` goes 1 → 2.
    #[tokio::test]
    async fn test_two_tier_dispatches_to_correct_model() {
        // Give each tier a 3-turn script so neither exhausts under the
        // 2 planner-routed + 1 executor-routed calls we make.
        let planner = MockModel::builder()
            .spec(spec_single("planner"))
            .push_text_turn("planner-1")
            .push_text_turn("planner-2")
            .push_text_turn("planner-3")
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("executor"))
            .push_text_turn("executor-1")
            .push_text_turn("executor-2")
            .push_text_turn("executor-3")
            .build();
        let tt = TwoTierModel::new(planner, executor);

        // Plan phase → planner
        let _ = tt
            .stream(request_with_phase(Phase::Plan), CancellationToken::new())
            .await
            .expect("plan stream");
        assert_eq!(
            tt.planner().call_count().expect("planner count"),
            1,
            "Plan phase must route to planner"
        );
        assert_eq!(
            tt.executor().call_count().expect("executor count"),
            0,
            "Plan phase must NOT hit executor"
        );

        // Act phase → executor
        let _ = tt
            .stream(request_with_phase(Phase::Act), CancellationToken::new())
            .await
            .expect("act stream");
        assert_eq!(
            tt.planner().call_count().expect("planner count"),
            1,
            "Act phase must NOT hit planner"
        );
        assert_eq!(
            tt.executor().call_count().expect("executor count"),
            1,
            "Act phase must route to executor"
        );

        // Reflect phase → planner
        let _ = tt
            .stream(request_with_phase(Phase::Reflect), CancellationToken::new())
            .await
            .expect("reflect stream");
        assert_eq!(
            tt.planner().call_count().expect("planner count"),
            2,
            "Reflect phase must route to planner"
        );
        assert_eq!(
            tt.executor().call_count().expect("executor count"),
            1,
            "Reflect phase must NOT hit executor"
        );
    }

    #[test]
    fn test_context_window_returns_min_of_both_tiers() {
        let planner = MockModel::builder()
            .spec(spec_single("planner"))
            .context_window(200_000)
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("executor"))
            .context_window(100_000)
            .build();
        let tt = TwoTierModel::new(planner, executor);
        assert_eq!(tt.context_window(), 100_000);

        // Reverse: executor larger, planner smaller — still min.
        let planner2 = MockModel::builder()
            .spec(spec_single("planner"))
            .context_window(50_000)
            .build();
        let executor2 = MockModel::builder()
            .spec(spec_single("executor"))
            .context_window(200_000)
            .build();
        let tt2 = TwoTierModel::new(planner2, executor2);
        assert_eq!(tt2.context_window(), 50_000);
    }

    #[test]
    fn test_pricing_returns_composite_two_tier() {
        let planner = MockModel::builder()
            .spec(spec_single("planner"))
            .pricing(pricing_single(15.0, 75.0))
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("executor"))
            .pricing(pricing_single(1.0, 5.0))
            .build();
        let tt = TwoTierModel::new(planner, executor);
        match tt.pricing() {
            Pricing::TwoTier { planner, executor } => {
                match *planner {
                    Pricing::Single {
                        prompt_per_million,
                        completion_per_million,
                        ..
                    } => {
                        assert!((prompt_per_million - 15.0).abs() < f64::EPSILON);
                        assert!((completion_per_million - 75.0).abs() < f64::EPSILON);
                    },
                    Pricing::TwoTier { .. } => panic!("planner must be Single inside TwoTier"),
                }
                match *executor {
                    Pricing::Single {
                        prompt_per_million,
                        completion_per_million,
                        ..
                    } => {
                        assert!((prompt_per_million - 1.0).abs() < f64::EPSILON);
                        assert!((completion_per_million - 5.0).abs() < f64::EPSILON);
                    },
                    Pricing::TwoTier { .. } => panic!("executor must be Single inside TwoTier"),
                }
            },
            Pricing::Single { .. } => panic!("TwoTierModel::pricing must be TwoTier variant"),
        }
    }

    #[test]
    fn test_spec_returns_composite_two_tier_by_reference() {
        let planner = MockModel::builder()
            .spec(spec_single("planner-name"))
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("executor-name"))
            .build();
        let tt = TwoTierModel::new(planner, executor);
        match tt.spec() {
            ModelSpec::TwoTier { planner, executor } => {
                match planner.as_ref() {
                    ModelSpec::Single { name, .. } => assert_eq!(name, "planner-name"),
                    ModelSpec::TwoTier { .. } => panic!("planner must be Single inside TwoTier"),
                }
                match executor.as_ref() {
                    ModelSpec::Single { name, .. } => assert_eq!(name, "executor-name"),
                    ModelSpec::TwoTier { .. } => panic!("executor must be Single inside TwoTier"),
                }
            },
            ModelSpec::Single { .. } => panic!("TwoTierModel::spec must be TwoTier variant"),
        }
    }

    #[test]
    fn test_composite_spec_and_pricing_serde_roundtrip() {
        // Composite `ModelSpec::TwoTier` + `Pricing::TwoTier` must
        // serde-roundtrip through JSON per Plan 03-00 tagged shape.
        let planner = MockModel::builder()
            .spec(spec_single("claude-opus-4-7"))
            .pricing(pricing_single(15.0, 75.0))
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("claude-haiku-4-5-20251001"))
            .pricing(pricing_single(1.0, 5.0))
            .build();
        let tt = TwoTierModel::new(planner, executor);

        let spec_json = serde_json::to_string(tt.spec()).expect("serialize spec");
        assert!(spec_json.contains("\"kind\":\"two_tier\""));
        let spec_back: ModelSpec = serde_json::from_str(&spec_json).expect("deserialize spec");
        assert_eq!(spec_back, *tt.spec());

        let pricing_json = serde_json::to_string(&tt.pricing()).expect("serialize pricing");
        assert!(pricing_json.contains("\"kind\":\"two_tier\""));
        let pricing_back: Pricing =
            serde_json::from_str(&pricing_json).expect("deserialize pricing");
        assert_eq!(pricing_back, tt.pricing());
    }

    /// D-05 load-bearing: `TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>`
    /// must compile and dispatch. This is the CLI-config-boundary case
    /// that unblocks Phase 8. A compile failure here breaks Phase 8.
    #[tokio::test]
    async fn test_arc_dyn_model_heterogeneous_composition_compiles_and_dispatches() {
        let planner: Arc<dyn Model> = Arc::new(
            MockModel::builder()
                .spec(spec_single("planner"))
                .push_text_turn("p")
                .build(),
        );
        let executor: Arc<dyn Model> = Arc::new(
            MockModel::builder()
                .spec(spec_single("executor"))
                .push_text_turn("e")
                .build(),
        );
        let tt: TwoTierModel<Arc<dyn Model>, Arc<dyn Model>> = TwoTierModel::new(planner, executor);

        // Dispatch Plan + Act to prove both tiers are reachable through
        // the Arc<dyn Model> indirection (exercises the blanket impl
        // `Model for Arc<M>` from helios-core/traits.rs).
        let _ = tt
            .stream(request_with_phase(Phase::Plan), CancellationToken::new())
            .await
            .expect("plan via Arc<dyn Model>");
        let _ = tt
            .stream(request_with_phase(Phase::Act), CancellationToken::new())
            .await
            .expect("act via Arc<dyn Model>");
    }

    #[test]
    fn test_default_pair_constructs_opus_and_haiku() {
        use secrecy::SecretString;
        let tt = TwoTierModel::default_pair(SecretString::from("test-key".to_owned()))
            .expect("default_pair must build");
        match tt.spec() {
            ModelSpec::TwoTier { planner, executor } => {
                match planner.as_ref() {
                    ModelSpec::Single { provider, name, .. } => {
                        assert_eq!(*provider, Provider::Anthropic);
                        assert_eq!(name, "claude-opus-4-7");
                    },
                    ModelSpec::TwoTier { .. } => panic!("planner must be Single"),
                }
                match executor.as_ref() {
                    ModelSpec::Single { provider, name, .. } => {
                        assert_eq!(*provider, Provider::Anthropic);
                        assert_eq!(name, "claude-haiku-4-5-20251001");
                    },
                    ModelSpec::TwoTier { .. } => panic!("executor must be Single"),
                }
            },
            ModelSpec::Single { .. } => panic!("default_pair spec must be TwoTier"),
        }
        // Both tiers are Anthropic claude-4-family → context_window_for
        // returns 200_000 for each → min == 200_000.
        assert_eq!(tt.context_window(), 200_000);
    }

    #[tokio::test]
    async fn test_pre_cancelled_token_does_not_block_stream_construction() {
        // MockModel doesn't block on cancel inside its body — the stream is
        // pre-built. The test only proves TwoTierModel forwards the token
        // without swallowing it (real-provider cancellation is covered by
        // `AnthropicModel` / `OpenAIModel` tests in Plans 03-02 / 03-03).
        let planner = MockModel::builder()
            .spec(spec_single("planner"))
            .push_text_turn("p")
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("executor"))
            .push_text_turn("e")
            .build();
        let tt = TwoTierModel::new(planner, executor);

        let cancel = CancellationToken::new();
        cancel.cancel();
        let _ = tt
            .stream(request_with_phase(Phase::Plan), cancel)
            .await
            .expect("pre-cancelled token must not block TwoTierModel construction");
    }

    #[test]
    fn test_debug_impl_redacts_via_inner_tier_debug() {
        // T-03-04-02 mitigation: Debug inherits each tier's secret-masking.
        // `AnthropicConfig::Debug` omits api_key entirely, so composing
        // two AnthropicModels through TwoTierModel::Debug must never
        // print raw key bytes.
        use secrecy::SecretString;
        let tt = TwoTierModel::default_pair(SecretString::from(
            "sk-ant-deadbeef-cafe-1234567890".to_owned(),
        ))
        .expect("default_pair");
        let dbg = format!("{tt:?}");
        assert!(
            !dbg.contains("sk-ant-deadbeef"),
            "Debug leaked api_key material: {dbg}"
        );
        assert!(
            !dbg.contains("cafe-1234567890"),
            "Debug leaked api_key material: {dbg}"
        );
        // Non-secret fields are fine: tier names visible via config.model_id.
        assert!(
            dbg.contains("claude-opus-4-7") || dbg.contains("TwoTierModel"),
            "Debug must at least print the struct name: {dbg}"
        );
    }

    #[tokio::test]
    async fn test_stream_event_reaches_caller_via_dispatch() {
        use futures::StreamExt;
        // Prove events survive the routing — not just call_count.
        let planner = MockModel::builder()
            .spec(spec_single("planner"))
            .push_events(vec![StreamEvent::Ping])
            .build();
        let executor = MockModel::builder()
            .spec(spec_single("executor"))
            .push_events(vec![StreamEvent::MessageStop])
            .build();
        let tt = TwoTierModel::new(planner, executor);

        let mut s = tt
            .stream(request_with_phase(Phase::Plan), CancellationToken::new())
            .await
            .expect("plan stream");
        let ev = s.next().await.expect("planner must emit Ping");
        assert!(matches!(ev, StreamEvent::Ping));

        let mut s = tt
            .stream(request_with_phase(Phase::Act), CancellationToken::new())
            .await
            .expect("act stream");
        let ev = s.next().await.expect("executor must emit MessageStop");
        assert!(matches!(ev, StreamEvent::MessageStop));
    }
}
