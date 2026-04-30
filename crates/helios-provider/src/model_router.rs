//! `ModelRouter` — phase-aware model selection with per-phase overrides and
//! fallback chain (T6, Phase 18).
//!
//! # Design
//!
//! `ModelRouter` sits above `TwoTierModel<P, E>` and adds two features:
//!
//! 1. **`PhaseOverrides`** — per-phase model substitution loaded from
//!    `<proj>/.helios/settings.toml` or a runtime model-picker override.
//!    When an override is present for a phase it *replaces* the default
//!    two-tier routing for that phase.
//!
//! 2. **Fallback chain** — an ordered `Vec<Arc<dyn Model>>` consulted when
//!    the selected model returns a `429` or `5xx` class error. Each chain
//!    entry is itself a `ResilientModelWrapper` with its own retry/circuit
//!    state. The router walks the chain until success; if all entries are
//!    exhausted it returns the last error.
//!
//! # Capability gate
//!
//! At router construction the `Act` phase model is checked for
//! `supports_tool_use()`. If the selected model (override or default executor)
//! returns `false`, construction fails with [`RouterError::NoToolUseCapability`].
//! This makes illegal configurations a startup error, not a runtime panic.
//!
//! # Layering
//!
//! `PhaseOverrides` and `RouterError` are defined in `helios-provider` (no I/O).
//! The router impl lives here and depends only on `helios-core` traits.

use std::sync::Arc;

use async_trait::async_trait;
use futures::stream::BoxStream;
use helios_core::error::{HeliosError, HeliosResult, ModelError};
use helios_core::event::StreamEvent;
use helios_core::model::{ModelRequest, ModelSpec, Phase, Pricing};
use helios_core::traits::{CancellationToken, Model};

/// Per-phase model override configuration.
///
/// `None` means "use the router default for this phase". Config types
/// carry no I/O — loading from `settings.toml` is done by the caller.
#[derive(Clone, Default)]
pub struct PhaseOverrides {
    /// Override for [`Phase::Plan`]. `None` = use default planner.
    pub plan: Option<Arc<dyn Model>>,
    /// Override for [`Phase::Act`]. `None` = use default executor.
    pub act: Option<Arc<dyn Model>>,
    /// Override for [`Phase::Reflect`]. `None` = use default planner.
    pub reflect: Option<Arc<dyn Model>>,
}

/// Errors produced at `ModelRouter` construction time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterError {
    /// The model selected for the Act phase does not support tool/function
    /// calling. Detected at construction time to prevent runtime surprises.
    NoToolUseCapability {
        /// Spec of the offending model.
        model_name: String,
    },
}

impl std::fmt::Display for RouterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoToolUseCapability { model_name } => write!(
                f,
                "model '{model_name}' does not support tool_use and cannot be used for Act phase"
            ),
        }
    }
}

impl std::error::Error for RouterError {}

/// Phase-aware model router with per-phase overrides and fallback chain.
///
/// # Fallback chain
///
/// Each fallback entry is consulted in order when the selected model fails
/// with a retryable error (`429`/`5xx`). Use `ResilientModelWrapper` as
/// entries to get per-entry retry/circuit state (advisor-recommended Option A).
pub struct ModelRouter {
    /// Default planner — used for Plan + Reflect when no override is set.
    planner: Arc<dyn Model>,
    /// Default executor — used for Act when no override is set.
    executor: Arc<dyn Model>,
    /// Per-phase overrides (optional).
    overrides: PhaseOverrides,
    /// Ordered fallback chain (consulted on `429`/`5xx` from the primary).
    fallback_chain: Vec<Arc<dyn Model>>,
}

impl std::fmt::Debug for ModelRouter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelRouter")
            .field("planner", self.planner.spec())
            .field("executor", self.executor.spec())
            .field("fallback_chain_len", &self.fallback_chain.len())
            .finish_non_exhaustive()
    }
}

impl ModelRouter {
    /// Construct a `ModelRouter` with a default planner + executor and optional
    /// phase overrides + fallback chain.
    ///
    /// # Errors
    ///
    /// Returns [`RouterError::NoToolUseCapability`] if the Act-phase model
    /// (override or default executor) does not support `tool_use`.
    pub fn new(
        planner: Arc<dyn Model>,
        executor: Arc<dyn Model>,
        overrides: PhaseOverrides,
        fallback_chain: Vec<Arc<dyn Model>>,
    ) -> Result<Self, RouterError> {
        // Capability gate: Act-phase model must support tool_use.
        let act_model = overrides.act.as_deref().unwrap_or(executor.as_ref());
        if !act_model.supports_tool_use() {
            return Err(RouterError::NoToolUseCapability {
                model_name: format!("{:?}", act_model.spec()),
            });
        }

        Ok(Self {
            planner,
            executor,
            overrides,
            fallback_chain,
        })
    }

    /// Route a phase to the appropriate model, applying overrides.
    ///
    /// Returns a shared reference to the selected model.
    #[must_use]
    pub fn route(&self, phase: Phase) -> Arc<dyn Model> {
        match phase {
            Phase::Plan => self
                .overrides
                .plan
                .clone()
                .unwrap_or_else(|| Arc::clone(&self.planner)),
            Phase::Act => self
                .overrides
                .act
                .clone()
                .unwrap_or_else(|| Arc::clone(&self.executor)),
            Phase::Reflect => self
                .overrides
                .reflect
                .clone()
                .unwrap_or_else(|| Arc::clone(&self.planner)),
        }
    }

    /// Stream a request through the routed model, with fallback on retryable
    /// errors (`429` / `5xx`).
    ///
    /// Walks the fallback chain until a model succeeds or all are exhausted.
    ///
    /// # Errors
    ///
    /// Returns the last error encountered if all models in the chain fail.
    pub async fn stream_with_fallback(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        let primary = self.route(req.phase);
        match primary.stream(req.clone(), cancel.clone()).await {
            Ok(stream) => Ok(stream),
            Err(ref e) if !is_retryable(e) => primary.stream(req, cancel).await,
            Err(first_err) => {
                // Walk fallback chain
                let mut last_err = first_err;
                for fallback in &self.fallback_chain {
                    match fallback.stream(req.clone(), cancel.clone()).await {
                        Ok(stream) => return Ok(stream),
                        Err(e) => last_err = e,
                    }
                }
                // All fallbacks exhausted — return last error.
                // TODO: emit EngineEvent::ModelExhausted when that variant exists.
                Err(HeliosError::Model(ModelError(format!(
                    "all models exhausted: {last_err}"
                ))))
            },
        }
    }
}

/// Returns `true` if the error is a retryable rate-limit or server error.
fn is_retryable(err: &HeliosError) -> bool {
    let msg = err.to_string();
    msg.contains("429")
        || msg.contains("rate_limit")
        || msg.contains("502")
        || msg.contains("503")
        || msg.contains("504")
}

/// `ModelRouter` implements [`Model`] so it can be used as a drop-in
/// replacement anywhere a `Model` is expected.
#[async_trait]
impl Model for ModelRouter {
    async fn stream(
        &self,
        req: ModelRequest,
        cancel: CancellationToken,
    ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
        self.stream_with_fallback(req, cancel).await
    }

    fn context_window(&self) -> u32 {
        self.planner
            .context_window()
            .min(self.executor.context_window())
    }

    fn pricing(&self) -> Pricing {
        self.planner.pricing()
    }

    fn spec(&self) -> &ModelSpec {
        self.planner.spec()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockModel;
    use futures::StreamExt;
    use helios_core::model::{Phase, Provider};
    use helios_core::traits::CancellationToken;

    fn minimal_request(phase: Phase) -> ModelRequest {
        ModelRequest {
            system: String::new(),
            messages: vec![],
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

    fn mock(text: &str) -> Arc<dyn Model> {
        Arc::new(MockModel::builder().push_text_turn(text).build())
    }

    /// Build a router with shared planner/executor for simple routing tests.
    fn simple_router(planner: Arc<dyn Model>, executor: Arc<dyn Model>) -> ModelRouter {
        ModelRouter::new(planner, executor, PhaseOverrides::default(), vec![])
            .expect("simple router must build without error")
    }

    // -----------------------------------------------------------------------
    // T6 Test 1: Plan and Reflect route to planner
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn router_routes_plan_and_reflect_to_planner() {
        // Planner scripted with 2 turns (plan + reflect).
        let planner: Arc<dyn Model> = Arc::new(
            MockModel::builder()
                .push_text_turn("plan-response")
                .push_text_turn("reflect-response")
                .build(),
        );
        let executor = mock("act-response");
        let router = simple_router(Arc::clone(&planner), executor);

        // Plan routes to planner
        let plan_routed = router.route(Phase::Plan);
        let plan_stream = plan_routed
            .stream(minimal_request(Phase::Plan), CancellationToken::new())
            .await
            .expect("plan stream must succeed");
        let plan_events: Vec<_> = plan_stream.collect().await;
        assert!(!plan_events.is_empty(), "plan stream must yield events");

        // Reflect routes to planner (same model, second scripted turn)
        let reflect_routed = router.route(Phase::Reflect);
        let reflect_stream = reflect_routed
            .stream(minimal_request(Phase::Reflect), CancellationToken::new())
            .await
            .expect("reflect stream must succeed");
        let reflect_events: Vec<_> = reflect_stream.collect().await;
        assert!(
            !reflect_events.is_empty(),
            "reflect stream must yield events"
        );
    }

    // -----------------------------------------------------------------------
    // T6 Test 2: Act routes to executor
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn router_routes_act_to_executor() {
        let planner = mock("planner");
        let executor = mock("executor-response");
        let router = simple_router(Arc::clone(&planner), Arc::clone(&executor));

        let act_routed = router.route(Phase::Act);
        // Verify the selected model is the executor (same Arc pointer)
        assert!(
            Arc::ptr_eq(&act_routed, &executor),
            "Act phase must route to executor"
        );
    }

    // -----------------------------------------------------------------------
    // T6 Test 3: PhaseOverride replaces default routing
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn router_phase_override_replaces_default() {
        let planner = mock("default-planner");
        let executor = mock("default-executor");
        let override_model: Arc<dyn Model> = mock("override-act-model");

        let overrides = PhaseOverrides {
            act: Some(Arc::clone(&override_model)),
            ..PhaseOverrides::default()
        };
        let router =
            ModelRouter::new(planner, executor, overrides, vec![]).expect("router must build");

        // Act should return the override model
        let act_routed = router.route(Phase::Act);
        assert!(
            Arc::ptr_eq(&act_routed, &override_model),
            "Act phase override must replace default executor"
        );

        // Plan should still use default planner (no override set)
        // We check by streaming and getting a result (planner has one scripted turn).
        let plan_stream = router
            .route(Phase::Plan)
            .stream(minimal_request(Phase::Plan), CancellationToken::new())
            .await
            .expect("plan stream must succeed");
        let plan_events: Vec<_> = plan_stream.collect().await;
        assert!(!plan_events.is_empty(), "plan phase must still work");
    }

    // -----------------------------------------------------------------------
    // T6 Test 4: Capability gate rejects non-tool-use model for Act
    // -----------------------------------------------------------------------

    #[tokio::test]
    async fn router_capability_gate_rejects_no_tool_use_for_act() {
        /// A model that explicitly does not support tool_use.
        struct NoToolUseModel {
            inner: MockModel,
            spec: ModelSpec,
        }

        #[async_trait]
        impl Model for NoToolUseModel {
            async fn stream(
                &self,
                req: ModelRequest,
                cancel: CancellationToken,
            ) -> HeliosResult<BoxStream<'static, StreamEvent>> {
                self.inner.stream(req, cancel).await
            }
            fn context_window(&self) -> u32 {
                4096
            }
            fn pricing(&self) -> Pricing {
                crate::pricing::unknown()
            }
            fn spec(&self) -> &ModelSpec {
                &self.spec
            }
            fn supports_tool_use(&self) -> bool {
                false
            }
        }

        let no_tools = Arc::new(NoToolUseModel {
            inner: MockModel::builder().build(),
            spec: ModelSpec::Single {
                provider: Provider::Mock,
                name: "no-tool-use-model".into(),
                version: None,
            },
        });

        let planner = mock("planner");
        let err = ModelRouter::new(planner, no_tools, PhaseOverrides::default(), vec![])
            .expect_err("router must reject executor without tool_use");

        assert!(
            matches!(err, RouterError::NoToolUseCapability { .. }),
            "expected NoToolUseCapability error, got: {err:?}"
        );
        assert!(
            err.to_string().contains("tool_use"),
            "error message must mention tool_use: {err}"
        );
    }
}
