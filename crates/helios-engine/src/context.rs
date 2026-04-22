//! `AgentContext` — generic composition of the eight engine deps.
//!
//! This module is the CANONICAL home for the [`Mode`] enum. The `policy`
//! module (plan 05-03) imports this type via `use crate::context::Mode;` — it
//! does NOT redeclare it. Impls on `Mode` elsewhere in the crate are permitted
//! because Rust allows impls on same-crate foreign-module types.
//!
//! Posture: zero-vtable hot path. All eight deps are `Arc<Concrete>`
//! monomorphized at `AgentContext` construction; `Box<dyn _>` is avoided per
//! CLAUDE.md "Hard rules". Hot-path dispatch therefore compiles to direct
//! calls (ENG-01 / D-01 / D-02 / D-27..D-31).

use std::sync::Arc;
use std::time::Duration;

use helios_core::traits::{
    CancellationToken, Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy, Sandbox,
    Verifier,
};

/// Permission mode gating tool execution.
///
/// Matches the five-layer cascade semantics of ENG-07 / D-17:
/// `Default` (normal gating), `Plan` (denies non-read-only tools), `Bypass`
/// (allows everything except explicit deny rules), `DontAsk` (denies unless
/// allow-listed), `AcceptEdits` (auto-allows `Edit`). The `auto` mode from
/// claude-code is deferred to v0.2.0 (ANT-only upstream).
///
/// CANONICAL DEFINITION — must not be redeclared in `policy/mod.rs` (B1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Standard cascade (deny > hook > allow > mode > ask).
    #[default]
    Default,
    /// Read-only exploration; denies any tool whose `is_read_only` is `false`.
    Plan,
    /// Allow everything except explicit deny rules.
    Bypass,
    /// Deny unless an explicit allow rule matches.
    DontAsk,
    /// Auto-allow `Edit` without user confirmation.
    AcceptEdits,
}

/// Generic agent-loop context — eight `Arc` deps, zero-vtable hot path.
///
/// Generic parameters bind at construction to concrete types; `AgentContext`
/// itself is `Clone` via the cheap `Arc` clones on every field.
///
/// # Tuning knobs
///
/// - `watchdog_duration` — idle budget before the stream watchdog trips
///   with [`helios_core::error::StreamTimeout`]. Default: 45 s (D-06).
/// - `compact_threshold` — proactive-compact ratio; when the effective
///   context occupies this fraction of the model's context window the loop
///   transitions into `Compacting` before streaming the next turn. Default:
///   0.80 (D-26-related).
/// - `max_turns` — turn budget before the loop surrenders with
///   [`helios_core::error::MaxTurns`]. Default: 50.
/// - `permission_mode` — current [`Mode`]; the policy cascade consults this
///   as its "mode" layer.
pub struct AgentContext<M, D, P, H, Mem, V, E, Sb>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    /// Model provider (typically `TwoTierModel<Planner, Executor>`).
    pub model: Arc<M>,
    /// Tool dispatcher (concrete `ToolDispatcher` from `helios-tools`).
    pub dispatcher: Arc<D>,
    /// Permission policy (five-layer cascade, plan 05-03).
    pub policy: Arc<P>,
    /// Hook engine (command-type handler, plan 05-04).
    pub hooks: Arc<H>,
    /// Memory port (`LunarisPort` in production, `InMemoryPort` in dev).
    pub memory: Arc<Mem>,
    /// Verifier (`TestRunnerVerifier` default, Phase 4 delivered).
    pub verifier: Arc<V>,
    /// Agent-event sink (TUI / SDK / NDJSON fan-out).
    pub sink: Arc<E>,
    /// Execution sandbox (`CubeSandbox` production / `LocalPtySandbox` dev).
    pub sandbox: Arc<Sb>,
    /// Cancellation token propagated to every async call in this session.
    pub cancel: CancellationToken,
    /// Idle budget before the stream watchdog trips (D-06).
    pub watchdog_duration: Duration,
    /// Proactive-compact ratio; `used / context_window >= threshold` triggers
    /// `Compacting`.
    pub compact_threshold: f32,
    /// Turn budget before [`helios_core::error::MaxTurns`].
    pub max_turns: u32,
    /// Current permission mode (consumed by the policy "mode" layer).
    pub permission_mode: Mode,
}

// Manual `Clone` impl — all fields are `Arc<_>` (cheap refcount bump) or
// `Copy` POD. The `#[derive(Clone)]` macro would auto-bound
// `M: Clone, D: Clone, ...` which none of our trait-bounded generics satisfy
// (the eight traits are NOT `Clone`); the manual impl sidesteps that.
impl<M, D, P, H, Mem, V, E, Sb> Clone for AgentContext<M, D, P, H, Mem, V, E, Sb>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    fn clone(&self) -> Self {
        Self {
            model: Arc::clone(&self.model),
            dispatcher: Arc::clone(&self.dispatcher),
            policy: Arc::clone(&self.policy),
            hooks: Arc::clone(&self.hooks),
            memory: Arc::clone(&self.memory),
            verifier: Arc::clone(&self.verifier),
            sink: Arc::clone(&self.sink),
            sandbox: Arc::clone(&self.sandbox),
            cancel: self.cancel.clone(),
            watchdog_duration: self.watchdog_duration,
            compact_threshold: self.compact_threshold,
            max_turns: self.max_turns,
            permission_mode: self.permission_mode,
        }
    }
}

impl<M, D, P, H, Mem, V, E, Sb> AgentContext<M, D, P, H, Mem, V, E, Sb>
where
    M: Model,
    D: Dispatcher,
    P: Policy,
    H: HookEngine,
    Mem: MemoryPort,
    V: Verifier,
    E: EventSink,
    Sb: Sandbox,
{
    /// Default stream watchdog idle budget — 45 s (D-06).
    pub const DEFAULT_WATCHDOG: Duration = Duration::from_secs(45);
    /// Default proactive-compact ratio (`used / context_window`).
    pub const DEFAULT_COMPACT_THRESHOLD: f32 = 0.80;
    /// Default turn cap before [`helios_core::error::MaxTurns`].
    pub const DEFAULT_MAX_TURNS: u32 = 50;

    /// Construct a context with default tuning knobs (45 s watchdog, 0.80
    /// compact threshold, 50 max turns, `Mode::Default`).
    ///
    /// The eight `Arc` deps and the cancellation token are caller-supplied —
    /// there are no provider defaults at the engine level. Consumers requiring
    /// non-default knobs mutate the returned struct directly (all tuning
    /// fields are `pub`).
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn new(
        model: Arc<M>,
        dispatcher: Arc<D>,
        policy: Arc<P>,
        hooks: Arc<H>,
        memory: Arc<Mem>,
        verifier: Arc<V>,
        sink: Arc<E>,
        sandbox: Arc<Sb>,
        cancel: CancellationToken,
    ) -> Self {
        Self {
            model,
            dispatcher,
            policy,
            hooks,
            memory,
            verifier,
            sink,
            sandbox,
            cancel,
            watchdog_duration: Self::DEFAULT_WATCHDOG,
            compact_threshold: Self::DEFAULT_COMPACT_THRESHOLD,
            max_turns: Self::DEFAULT_MAX_TURNS,
            permission_mode: Mode::Default,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Mode;

    #[test]
    fn mode_default_is_default() {
        assert_eq!(Mode::default(), Mode::Default);
    }

    #[test]
    fn mode_copy() {
        let a = Mode::Plan;
        let b = a;
        assert_eq!(a, b);
    }
    // NOTE: per plan 05-00 B2, a generic-parameter unit test for the three
    // DEFAULT_* constants is intentionally absent; the integration test
    // `test_agent_context_defaults` in `tests/context_construct.rs` covers
    // the same truth without the trait-bound gymnastics the earlier draft
    // required.
}
