#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-provider` — `Model`-trait adapters for Anthropic Messages +
//! `OpenAI` Chat Completions + `MockModel` (Plan 03-01 Task 2) +
//! `ProviderRegistry` (Plan 03-01 Task 3) + `TwoTierModel` (Plan 03-04).
//!
//! # Wave 2 scaffold (Plan 03-01)
//!
//! Task 1 lands the foundational modules every wave-3 plan depends on:
//!
//! - [`anthropic`] — SSE adapter facade. Plan 03-01 ships a stub
//!   [`anthropic::AnthropicModel`] type reservation + real
//!   [`anthropic::AnthropicConfig`]; Plan 03-02 populates the adapter.
//! - [`openai`] — same shape for `OpenAI` Chat Completions; Plan 03-03
//!   populates.
//! - [`arc_model`] — blanket `impl<M: Model + ?Sized> Model for Arc<M>`
//!   (D-05) so `TwoTierModel<Arc<dyn Model>, Arc<dyn Model>>` composes at
//!   the CLI config boundary (Phase 8).
//! - [`error`] — shared `shape_error` helper formatting provider errors
//!   as `"provider=<name> code=<code> message=<msg>"` (D-04).
//! - [`pricing`] — static [`pricing::KNOWN_PRICING`] table +
//!   [`pricing::is_known`] predicate + [`pricing::PricingOverride`] hook
//!   (D-09).
//! - [`retry`] — [`retry::RetryPolicy`] shared config type consumed by
//!   `AnthropicConfig` + `OpenAIConfig` (D-04).
//!
//! Task 2 adds [`mock`] with [`mock::MockModel`] + builder; Task 3 adds
//! [`registry`] with [`registry::ProviderRegistry`]; Plan 03-04 adds
//! `two_tier::TwoTierModel<P, E>`.

pub mod anthropic;
pub mod arc_model;
pub mod cost_tracker;
pub mod error;
pub mod mock;
pub mod model_router;
pub mod ollama;
pub mod openai;
pub mod openai_compat;
pub mod openrouter;
pub mod pricing;
pub mod rate_limiter;
pub mod registry;
pub mod resilience;
pub mod retry;
pub mod two_tier;

pub use anthropic::{AnthropicConfig, AnthropicModel, CacheControlPolicy};
pub use cost_tracker::{CostConfig, CostEvent, CostTracker};
pub use mock::{MockModel, MockModelBuilder};
pub use model_router::{ModelRouter, PhaseOverrides, RouterError};
pub use ollama::OllamaModel;
pub use openai::{OpenAIConfig, OpenAIModel};
pub use openai_compat::{CompatError, OpenAICompatModel};
pub use openrouter::OpenRouterModel;
pub use pricing::{
    KNOWN_PRICING, PricingOverride, ProviderModelKey, free_override, is_known, lookup,
};
pub use rate_limiter::{
    AcquireResult, ProviderLimitConfig, ProviderRateLimiter, RateLimiterRegistry,
};
pub use registry::{ProviderFactory, ProviderRegistry};
pub use resilience::{
    CircuitBreaker, CircuitState, ResilienceConfig, ResilienceEvent, ResilientModelWrapper,
};
pub use retry::RetryPolicy;
pub use two_tier::TwoTierModel;
