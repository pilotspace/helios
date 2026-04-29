#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-engine` — the four-phase Plan → Act → Verify → Reflect loop plus
//! internal `hooks` and `policy` modules.
//!
//! Wave 1 (plan 05-00) ships only the scaffolding surface: the generic
//! [`AgentContext`] composition struct and the canonical [`Mode`] enum.
//! Subsequent waves populate `run()`, `consume_stream_with_watchdog`,
//! `dispatch_parallel`, the policy cascade, the command-type hook engine, the
//! subagent spawner, and the HELIOS.md composer.

pub mod context;
pub mod dispatch;
mod error_ext;
pub mod headless;
pub mod helios_md;
pub mod hooks;
pub mod policy;
pub mod replay;
pub mod run;
pub mod stream;
pub mod subagent;
pub mod testing;
pub mod verify_phase;
pub mod watchdog;

pub use context::{AgentContext, Mode};
pub use dispatch::{FilteredDispatcher, dispatch_parallel, dispatch_parallel_with_session};
pub use headless::{HeadlessConfig, HeadlessOutcome, run_headless};
pub use helios_md::{HeliosMd, MAX_COMPOSED_BYTES};
// B1: do NOT re-export `Mode` from `policy` — `Mode` is canonically re-exported
// from `context` above. Duplicating would be an ambiguous re-export.
pub use policy::{CompiledGlob, Policy, Rule};
pub use replay::EventReplayService;
pub use run::{SessionOutcome, run};
pub use stream::consume_stream_with_watchdog;
pub use subagent::{InProcessSpawner, NullSink, SubagentRuntime};
pub use verify_phase::verify_phase;
pub use watchdog::{DEFAULT_IDLE_BUDGET, StreamOutcome, ToolUseBlock};
