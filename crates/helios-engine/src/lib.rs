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
mod error_ext;

pub use context::{AgentContext, Mode};
