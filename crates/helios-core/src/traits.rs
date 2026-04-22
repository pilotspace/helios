//! Trait contracts — the 10 abstract-injection points the four-phase loop
//! composes.
//!
//! Populated by **Plan 01-04** with:
//! - `Model` — streaming LLM facade (async, `BoxStream<StreamEvent>`)
//! - `Dispatcher` — tool dispatch (async, `BoxStream<ToolEvent>`)
//! - `Policy` — permission cascade (sync, `Decision`)
//! - `HookEngine` — command-type hook firing (async, `Vec<HookOutcome>`)
//! - `MemoryPort` — canonical retrieval surface (`recall(query) -> Vec<Episode>`)
//! - `Verifier` — mandatory per-step verify gate (`verify(step, artifacts) -> VerifyOutcome`)
//! - `EventSink` — agent-event persistence / stream
//! - `Spawner` — subagent spawning with depth cap
//! - `Sandbox` — exec isolation (`CubeSandbox` / `LocalPty`)
//! - `Tool` — individual tool contract
//!
//! Every trait is `Send + Sync + 'static` and (where async) `#[async_trait]`-
//! decorated to stay object-safe for registry use. Plan 01-04 also re-exports
//! `tokio_util::sync::CancellationToken` for consumers.
//!
//! This stub exists so `cargo build` stays green while Plan 01-04 executes;
//! `lib.rs` pre-registers the module.
