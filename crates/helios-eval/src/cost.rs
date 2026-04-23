//! `CostTracker` + `CostTrackerSink` — per-session / per-model token
//! accounting that composes alongside `EvalRunner` (D-30 — no
//! `AgentContext` mutation).
//!
//! # Design
//!
//! - [`CostTracker`] accumulates [`TokenUsage`] keyed by
//!   `(SessionId, ModelSpec)` under a `parking_lot::Mutex`. Picked over
//!   `tokio::sync::Mutex` because the critical section is pure arithmetic
//!   — no `.await` inside the guard — and `parking_lot::Mutex` does not
//!   trip `clippy::await_holding_lock` under dev cfg (RESEARCH §3 note).
//! - [`CostTrackerSink`] is a chain-of-responsibility
//!   [`EventSink`](helios_core::traits::EventSink) adapter: it pattern-
//!   matches on `AssistantMessage { usage: Some(..) }`,
//!   `SessionFinished { usage }`, and `MessageDelta { usage: Some(..) }`,
//!   forwards *every* event to an inner sink unchanged, and records the
//!   usage into a shared tracker. Bound to a single `(SessionId,
//!   ModelSpec)` at construction — the runner constructs one sink per
//!   task.
//! - USD math lives in [`pricing_to_usd`], which treats a [`Pricing`]
//!   whose prompt + completion rates are both zero (the sentinel
//!   [`helios_provider::pricing::unknown`] returns) as "unknown" and
//!   flips the aggregate `usd_total` to `None`. N-02 is deferred to 07-03
//!   when D-33's `:free` override lands.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use helios_core::event::AgentEvent;
use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Pricing, TokenUsage};
use helios_core::traits::{ApprovalPrompt, ApprovalResponse, EventSink};
use helios_provider::pricing::{PricingOverride, free_override, lookup};
use parking_lot::Mutex;

use crate::scorecard::CostBreakdown;

/// Per-(SessionId, ModelSpec) token counters.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct TokenCounts {
    /// Prompt tokens observed.
    pub prompt: u64,
    /// Completion tokens observed.
    pub completion: u64,
    /// Cache-read tokens observed.
    pub cache_read: u64,
    /// Cache-creation tokens observed.
    pub cache_creation: u64,
}

impl TokenCounts {
    /// Add a [`TokenUsage`] observation to this counter.
    pub fn add(&mut self, u: &TokenUsage) {
        self.prompt += u64::from(u.prompt_tokens);
        self.completion += u64::from(u.completion_tokens);
        self.cache_read += u64::from(u.cache_read_tokens);
        self.cache_creation += u64::from(u.cache_creation_tokens);
    }
}

#[derive(Default)]
struct Inner {
    per_session_model: HashMap<(SessionId, ModelSpec), TokenCounts>,
}

/// Accumulates token usage per `(SessionId, ModelSpec)`. Consume via
/// [`CostTracker::snapshot_for_session`] (per-task scorecard row) or
/// [`CostTracker::snapshot_aggregate`] (scorecard `aggregate.cost`).
pub struct CostTracker {
    inner: Mutex<Inner>,
    /// Active model spec — consulted by [`CostTrackerSink`] when
    /// attributing events that don't carry a per-event spec.
    default_spec: ModelSpec,
    /// Runtime overrides; reserved for 07-03 D-33 free-tier handling.
    overrides: Vec<PricingOverride>,
}

impl CostTracker {
    /// Construct an empty tracker whose default spec is `default_spec`.
    #[must_use]
    pub fn new(default_spec: ModelSpec) -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
            default_spec,
            overrides: Vec::new(),
        }
    }

    /// Register a set of pricing overrides. Plan 07-03 Task 4 consumes
    /// this hook to short-circuit `:free` OpenRouter slugs — today's
    /// `pricing_to_usd` path ignores it because the override match table
    /// is not yet wired. Kept on the surface so 07-03 lands without a
    /// signature change.
    #[must_use]
    pub fn with_overrides(mut self, overrides: Vec<PricingOverride>) -> Self {
        self.overrides = overrides;
        self
    }

    /// Return the default spec the tracker was constructed with.
    #[must_use]
    pub fn default_spec(&self) -> &ModelSpec {
        &self.default_spec
    }

    /// Return the registered overrides (reserved for 07-03).
    #[must_use]
    pub fn overrides(&self) -> &[PricingOverride] {
        &self.overrides
    }

    /// Record a `usage` event against `(sid, spec)`. Pure arithmetic —
    /// does not await.
    pub fn record(&self, sid: SessionId, spec: ModelSpec, usage: &TokenUsage) {
        let mut g = self.inner.lock();
        g.per_session_model
            .entry((sid, spec))
            .or_default()
            .add(usage);
    }

    /// Snapshot the per-session cost row. Iterates every `(SessionId,
    /// ModelSpec)` bucket whose sid equals `sid`. `usd_total = None` when
    /// any contributing model's pricing is unknown.
    #[must_use]
    pub fn snapshot_for_session(&self, sid: SessionId) -> CostBreakdown {
        let g = self.inner.lock();
        accumulate(g.per_session_model.iter().filter(|((s, _), _)| *s == sid))
    }

    /// Snapshot the aggregate cost across every session.
    #[must_use]
    pub fn snapshot_aggregate(&self) -> CostBreakdown {
        let g = self.inner.lock();
        accumulate(g.per_session_model.iter())
    }
}

/// Sum token counters + USD across an iterator of
/// `((SessionId, ModelSpec), TokenCounts)` references.
fn accumulate<'a, I>(entries: I) -> CostBreakdown
where
    I: Iterator<Item = (&'a (SessionId, ModelSpec), &'a TokenCounts)>,
{
    let mut acc = CostBreakdown::zero();
    let mut usd: f64 = 0.0;
    let mut any_unknown = false;
    for ((_, spec), c) in entries {
        acc.prompt_tokens += c.prompt;
        acc.completion_tokens += c.completion;
        acc.cache_read_tokens += c.cache_read;
        acc.cache_creation_tokens += c.cache_creation;
        // D-33: `:free` suffix short-circuit. Applied BEFORE `lookup` so a
        // true-zero free-tier slug (e.g. `google/gemma-4-26b-a4b-it:free`)
        // resolves to `Some(0.0)` instead of being misread as "pricing
        // unknown" by the historical zero-rate-sentinel heuristic in
        // `pricing_to_usd`. TwoTier is handled per-tier by `resolve_pricing`.
        if let Some(usd_for_bucket) = free_usd_for(spec) {
            usd += usd_for_bucket;
            continue;
        }
        match pricing_to_usd(&resolve_pricing(spec), c) {
            Some(v) => usd += v,
            None => any_unknown = true,
        }
    }
    acc.usd_total = if any_unknown { None } else { Some(usd) };
    acc
}

/// D-33 — per-tier `:free` short-circuit aware pricing resolution.
///
/// For `ModelSpec::Single`, returns `free_override(name)` if the slug ends
/// in `:free`, otherwise delegates to [`lookup`]. For `ModelSpec::TwoTier`,
/// applies the override independently to each tier and composes a
/// [`Pricing::TwoTier`] so `pricing_to_usd` can attribute each tier
/// correctly.
fn resolve_pricing(spec: &ModelSpec) -> Pricing {
    match spec {
        ModelSpec::Single { name, .. } => free_override(name).unwrap_or_else(|| lookup(spec)),
        ModelSpec::TwoTier { planner, executor } => Pricing::TwoTier {
            planner: Box::new(resolve_pricing(planner)),
            executor: Box::new(resolve_pricing(executor)),
        },
    }
}

/// D-33 — returns `Some(0.0)` when every tier of `spec` is `:free`.
/// Returns `None` when any tier lacks the `:free` suffix, signalling that
/// the caller should fall through to the standard `pricing_to_usd` path.
fn free_usd_for(spec: &ModelSpec) -> Option<f64> {
    match spec {
        ModelSpec::Single { name, .. } => free_override(name).map(|_| 0.0),
        ModelSpec::TwoTier { planner, executor } => {
            match (free_usd_for(planner), free_usd_for(executor)) {
                (Some(_), Some(_)) => Some(0.0),
                _ => None,
            }
        },
    }
}

/// Compute USD for `c` tokens at `p` rates. Returns `None` when `p` is
/// the [`helios_provider::pricing::unknown`] sentinel (both prompt +
/// completion rates are zero).
fn pricing_to_usd(p: &Pricing, c: &TokenCounts) -> Option<f64> {
    match p {
        Pricing::Single {
            prompt_per_million,
            completion_per_million,
            cache_read_per_million,
            cache_write_per_million,
        } => {
            // Zero-sentinel: helios_provider::pricing::unknown() returns
            // Single { 0.0, 0.0, None, None }. We can't distinguish this
            // from an imagined "free tier" today; 07-03 D-33 replaces
            // the heuristic with a `:free` override on the sink side.
            if *prompt_per_million == 0.0 && *completion_per_million == 0.0 {
                return None;
            }
            let mut v = (c.prompt as f64).mul_add(
                *prompt_per_million / 1_000_000.0,
                (c.completion as f64) * *completion_per_million / 1_000_000.0,
            );
            if let Some(r) = cache_read_per_million {
                v += (c.cache_read as f64) * *r / 1_000_000.0;
            }
            if let Some(w) = cache_write_per_million {
                v += (c.cache_creation as f64) * *w / 1_000_000.0;
            }
            Some(v)
        },
        // Composite TwoTier pricing is rare at this layer — the engine
        // routes planner vs executor calls as distinct `ModelSpec`
        // records via `TwoTierModel`. If we land here, attribute the
        // whole bucket to the planner tier.
        Pricing::TwoTier { planner, .. } => pricing_to_usd(planner, c),
    }
}

/// [`EventSink`] adapter — observes token-bearing [`AgentEvent`] variants
/// and records them into a shared [`CostTracker`], then forwards every
/// event unchanged to `inner`. Bound to a single `(SessionId, ModelSpec)`
/// at construction — the runner wires one sink per task.
pub struct CostTrackerSink<Inner: EventSink> {
    tracker: Arc<CostTracker>,
    inner: Arc<Inner>,
    sid: SessionId,
    spec: ModelSpec,
}

impl<Inner: EventSink> CostTrackerSink<Inner> {
    /// Construct a sink wired to `(sid, spec)`. Consumes `Arc`s so the
    /// runner can share the tracker across tasks and the inner sink
    /// across whatever its owner needs.
    pub fn new(
        tracker: Arc<CostTracker>,
        inner: Arc<Inner>,
        sid: SessionId,
        spec: ModelSpec,
    ) -> Self {
        Self {
            tracker,
            inner,
            sid,
            spec,
        }
    }
}

#[async_trait]
impl<Inner: EventSink> EventSink for CostTrackerSink<Inner> {
    async fn emit(&self, ev: AgentEvent) {
        // Observe before forwarding — pure arithmetic, no awaits inside
        // the tracker mutex critical section.
        match &ev {
            AgentEvent::AssistantMessage(m) => {
                if let Some(u) = m.usage.as_ref() {
                    self.tracker.record(self.sid, self.spec.clone(), u);
                }
            },
            AgentEvent::SessionFinished { usage } => {
                self.tracker.record(self.sid, self.spec.clone(), usage);
            },
            AgentEvent::Stream(helios_core::event::StreamEvent::MessageDelta {
                usage: Some(u),
                ..
            }) => {
                self.tracker.record(self.sid, self.spec.clone(), u);
            },
            _ => {},
        }
        self.inner.emit(ev).await;
    }

    async fn ask_user(&self, prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        self.inner.ask_user(prompt).await
    }
}

#[cfg(test)]
mod tests {
    use super::{CostTracker, TokenCounts, pricing_to_usd};
    use helios_core::id::SessionId;
    use helios_core::model::{ModelSpec, Pricing, Provider, TokenUsage};

    fn anth(name: &str) -> ModelSpec {
        ModelSpec::Single {
            provider: Provider::Anthropic,
            name: name.to_owned(),
            version: None,
        }
    }

    #[test]
    fn token_counts_add_widens_to_u64() {
        let mut t = TokenCounts::default();
        t.add(&TokenUsage {
            prompt_tokens: u32::MAX,
            completion_tokens: 1,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
        });
        t.add(&TokenUsage {
            prompt_tokens: 1,
            completion_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
        });
        assert_eq!(t.prompt, u64::from(u32::MAX) + 1);
    }

    #[test]
    fn pricing_to_usd_zero_sentinel_returns_none() {
        let p = Pricing::Single {
            prompt_per_million: 0.0,
            completion_per_million: 0.0,
            cache_read_per_million: None,
            cache_write_per_million: None,
        };
        assert_eq!(
            pricing_to_usd(
                &p,
                &TokenCounts {
                    prompt: 1000,
                    completion: 500,
                    cache_read: 0,
                    cache_creation: 0,
                }
            ),
            None
        );
    }

    #[test]
    fn tracker_default_spec_roundtrips() {
        let spec = anth("claude-opus-4-7");
        let t = CostTracker::new(spec.clone());
        assert_eq!(t.default_spec(), &spec);
        assert!(t.overrides().is_empty());
    }

    #[test]
    fn aggregate_empty_tracker_yields_some_zero_usd() {
        let t = CostTracker::new(anth("claude-opus-4-7"));
        let agg = t.snapshot_aggregate();
        assert_eq!(agg.prompt_tokens, 0);
        assert_eq!(agg.usd_total, Some(0.0));
    }

    #[test]
    fn cost_tracker_sink_zero_rate_for_free_slug() {
        // D-33 evidence path: the sink consults `free_override` BEFORE
        // falling back to `pricing::lookup`. A slug ending `:free` must
        // produce `Some(0.0)` on snapshot even for large token counts —
        // proves the short-circuit runs ahead of the zero-rate-sentinel
        // heuristic that would otherwise flip the aggregate to `None`.
        let spec = ModelSpec::Single {
            provider: Provider::Custom,
            name: "google/gemma-4-26b-a4b-it:free".to_owned(),
            version: None,
        };
        let tracker = CostTracker::new(spec.clone());
        let sid = SessionId::new();
        tracker.record(
            sid,
            spec.clone(),
            &TokenUsage {
                prompt_tokens: 1_000_000,
                completion_tokens: 1_000_000,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
            },
        );
        let row = tracker.snapshot_for_session(sid);
        assert_eq!(row.prompt_tokens, 1_000_000);
        assert_eq!(row.completion_tokens, 1_000_000);
        assert_eq!(
            row.usd_total,
            Some(0.0),
            "free-tier slug must resolve to $0.00, not None (unknown)"
        );
        // Aggregate across the whole tracker must agree.
        let agg = tracker.snapshot_aggregate();
        assert_eq!(agg.usd_total, Some(0.0));
    }

    #[test]
    fn snapshot_for_missing_session_is_zero() {
        let t = CostTracker::new(anth("claude-opus-4-7"));
        let c = t.snapshot_for_session(SessionId::new());
        assert_eq!(c.prompt_tokens, 0);
        assert_eq!(c.usd_total, Some(0.0));
    }
}
