#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![allow(deprecated)] // ADR-0003a: MemoryPort deprecated bridges — removed in v1.0-beta
#![deny(clippy::await_holding_lock)]

//! `helios-eval` — Helios benchmark harness.
//!
//! Wraps the Helios agent loop (Plan → Act → Verify → Reflect) as a
//! reproducible benchmark runner for Scale SEAL's standardized methodology.
//! Ships four [`suite::BenchmarkSuite`] impls (SWE-Bench Pro, τ-Bench
//! Retail, τ-Bench Airline, GAIA Level 1), session-scoped recall isolation,
//! bi-temporal replay via Lunaris, per-session cost tracking, and
//! reproducibility metadata.
//!
//! Plan 07-00 lands the crate skeleton + core types. Downstream plans
//! (07-01 suites, 07-02 runner + session scope, 07-03 replay + binary +
//! OpenRouter evidence run) populate the remaining modules.

pub mod aggregator;
pub mod chaos_collector;
pub mod contamination;
pub mod cost;
pub mod error;
pub mod perf_collector;
pub mod replay;
pub mod repro;
pub mod runner;
pub mod scorecard;
pub mod session_scope;
pub mod suite;
pub mod task;

pub use aggregator::{AlphaShipGateReport, GateResult, ScorecardMetadata, ShipGateVerdict};
pub use chaos_collector::{ChaosCollector, ChaosGateResults};
pub use contamination::{Contamination, Risk};
pub use cost::{CostTracker, CostTrackerSink};
pub use error::{EvalError, EvalResult};
pub use perf_collector::{PerfCollector, PerfGateResults};
pub use replay::{ReplayReport, from_scorecard};
pub use repro::Reproducibility;
pub use runner::EvalRunner;
pub use scorecard::{AggregateScore, CostBreakdown, Scorecard};
pub use session_scope::SessionScopedMemory;
pub use suite::BenchmarkSuite;
pub use task::{BenchmarkTask, TaskMetadata, TaskOutcome, TaskScore};
