#![forbid(unsafe_code)]
#![warn(missing_docs)]

//! `helios-cli` — library surface backing the `helios` binary.
//!
//! # Wave 1 (plan 08-00) invariant
//!
//! Every submodule the full CLI needs is `pub mod`-declared here. Waves 2
//! and 3 (plans 08-01, 08-02) MUST NOT add new `pub mod` lines to this
//! file — they append function bodies to the pre-declared modules only.
//! See `.planning/phases/08-cli-python-sdk/08-TASK-GRAPH.md §File Ownership
//! Matrix` for the single-writer contract.
//!
//! # Modules
//!
//! - [`cli`] — clap 4 derive tree (`Cli`, `Commands`, `SessionCmd`,
//!   `OutputFormat`) + per-subcommand `run()` stubs.
//! - [`config`] — figment-based layered `settings.json` loader with
//!   array-concat hook merge and `--bare` short-circuit.
//! - [`consent`] — `TerminalBypassConsent` implementation of
//!   [`helios_sandbox::consent::BypassConsent`].
//! - [`exit`] — `HeliosError` → process exit-code mapper (CLI-04).
//! - [`runner`] — shared runner builder (populated by 08-01 / 08-02).
//! - [`signal`] — Ctrl+C handler (populated by 08-01).
//! - [`sinks`] — `AgentEvent` fan-out sinks (populated by 08-01).
//! - [`verify_tracker`] — `VerifyTrackerSink` (observes
//!   `AgentEvent::VerifyResult` to disambiguate exit codes 4 vs. 5).

pub mod cli;
pub mod config;
pub mod consent;
pub mod exit;
pub mod mcp;
pub mod runner;
pub mod signal;
pub mod sinks;
pub mod verify_tracker;
