//! Compile-time assertions for `helios_core::traits`.
//!
//! Plan 01-04 task 01-04-02 (CORE-04). Every public trait in
//! [`helios_core::traits`] MUST be:
//!
//! 1. `Send + Sync + 'static` — so the engine can share instances across tasks
//!    and store them behind `Arc`.
//! 2. Object-safe — so `Arc<dyn Trait>` compiles (registries rely on this).
//!
//! These properties are enforced at compile time by the `is_send_sync_static`
//! generic below and by holding `Arc<dyn Trait>` values inside
//! `fn _hold_arcs(...)`. If either invariant breaks, this integration test
//! fails to compile, which is the intended failure mode — a runtime failure
//! would be too late.

use std::sync::Arc;

use helios_core::traits::{
    Dispatcher, EventSink, HookEngine, MemoryPort, Model, Policy, Sandbox, Spawner, Tool, Verifier,
};

/// The only work this helper does is bound `T: Send + Sync + 'static`; using
/// it with `::<dyn Trait>` proves the trait is itself `Send + Sync + 'static`
/// AND object-safe (else the `dyn Trait` existential would not type-check).
fn is_send_sync_static<T: Send + Sync + 'static + ?Sized>() {}

#[test]
fn all_traits_are_send_sync_static() {
    is_send_sync_static::<dyn Model>();
    is_send_sync_static::<dyn Dispatcher>();
    is_send_sync_static::<dyn Policy>();
    is_send_sync_static::<dyn HookEngine>();
    is_send_sync_static::<dyn MemoryPort>();
    is_send_sync_static::<dyn Verifier>();
    is_send_sync_static::<dyn EventSink>();
    is_send_sync_static::<dyn Spawner>();
    is_send_sync_static::<dyn Sandbox>();
    is_send_sync_static::<dyn Tool>();
}

#[test]
fn all_traits_are_object_safe() {
    // The compile-time proof is the signature itself: accepting an
    // `Arc<dyn Trait>` requires the trait be object-safe. The runtime body is
    // therefore a no-op — compilation is the assertion. Wide argument list is
    // load-bearing (one slot per trait); silence clippy.
    #[allow(clippy::too_many_arguments)]
    fn _hold_arcs(
        _: Arc<dyn Model>,
        _: Arc<dyn Dispatcher>,
        _: Arc<dyn Policy>,
        _: Arc<dyn HookEngine>,
        _: Arc<dyn MemoryPort>,
        _: Arc<dyn Verifier>,
        _: Arc<dyn EventSink>,
        _: Arc<dyn Spawner>,
        _: Arc<dyn Sandbox>,
        _: Arc<dyn Tool>,
    ) {
    }
    // Silence "function is never used" on some compiler versions. The
    // function's existence is what the compiler already checked.
    let _ = _hold_arcs
        as fn(
            Arc<dyn Model>,
            Arc<dyn Dispatcher>,
            Arc<dyn Policy>,
            Arc<dyn HookEngine>,
            Arc<dyn MemoryPort>,
            Arc<dyn Verifier>,
            Arc<dyn EventSink>,
            Arc<dyn Spawner>,
            Arc<dyn Sandbox>,
            Arc<dyn Tool>,
        );
}

#[test]
fn tool_registry_pattern_compiles() {
    // Heterogeneous registry pattern: `HashMap<String, Arc<dyn Tool>>` is the
    // canonical `ToolRegistry` shape (Phase 4). If `Tool` lost object-safety,
    // this line would fail to compile.
    let _m: std::collections::HashMap<String, Arc<dyn Tool>> =
        std::collections::HashMap::new();

    // Also exercise the `Vec<Arc<dyn EventSink>>` fan-out pattern the engine
    // uses to broadcast AgentEvents.
    let _sinks: Vec<Arc<dyn EventSink>> = Vec::new();
}
