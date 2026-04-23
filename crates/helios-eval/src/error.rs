//! `EvalError` + `EvalResult` — crate-level error taxonomy.
//!
//! Wraps lower-level Helios + std errors via `#[from]`. Variants are shaped
//! so the scorecard emitter, cost tracker, and runner can all surface
//! typed failures without stringly-typed matching.

use helios_core::error::HeliosError;
use helios_core::id::SessionId;
use helios_core::model::ModelSpec;

/// Result alias for `helios-eval`.
pub type EvalResult<T> = std::result::Result<T, EvalError>;

/// Crate-level error enum. Not `Clone` — `HeliosError` is not `Clone`.
#[derive(thiserror::Error, Debug)]
pub enum EvalError {
    /// Failed to parse a dataset / scorecard JSON document.
    #[error("dataset parse: {0}")]
    DatasetParse(#[from] serde_json::Error),

    /// Underlying I/O failure.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),

    /// A session referenced by the scorecard was not found in the runner's
    /// in-memory registry (replay path — 07-03).
    #[error("session {0} not in scorecard")]
    SessionNotInScorecard(SessionId),

    /// Strict-no-contamination mode rejected the scorecard — at least one
    /// per-task row reports [`crate::Risk::High`].
    #[error("strict contamination violation: {high_risk_tasks:?}")]
    StrictContaminationViolation {
        /// Task IDs whose contamination risk is `High`.
        high_risk_tasks: Vec<String>,
    },

    /// No pricing row is known for the supplied [`ModelSpec`] — surfaces so
    /// scorecard callers can choose to tolerate `usd_total = None`.
    #[error("pricing unknown for model: {0:?}")]
    PricingUnknown(ModelSpec),

    /// Replay path rejected — supplied HLC is before any persisted episode
    /// for the target session, or the memory port does not support
    /// bi-temporal reads.
    #[error("replay not supported: {0}")]
    ReplayNotSupported(String),

    /// Wrapped Helios engine error (runner / sandbox / model / memory).
    #[error("engine: {0}")]
    Engine(#[from] HeliosError),

    /// `PerfCollector` I/O failure while reading criterion `estimates.json`.
    /// Wraps `std::io::Error` with the offending path so the scorecard
    /// emitter can surface which bench file went bad.
    #[error("perf collector io: {path}: {source}")]
    PerfCollectorIo {
        /// Absolute / relative path to the `estimates.json` file.
        path: std::path::PathBuf,
        /// Underlying `std::io::Error`.
        source: std::io::Error,
    },

    /// `PerfCollector` JSON-parse failure. `estimates.json` exists but
    /// does not match the criterion schema (missing `mean.point_estimate`,
    /// malformed JSON, …).
    #[error("perf collector parse: {path}: {source}")]
    PerfCollectorParse {
        /// Absolute / relative path to the `estimates.json` file.
        path: std::path::PathBuf,
        /// Underlying `serde_json::Error`.
        source: serde_json::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::{EvalError, EvalResult};

    #[test]
    fn display_strict_contamination_names_tasks() {
        let e = EvalError::StrictContaminationViolation {
            high_risk_tasks: vec!["django__1".into()],
        };
        let msg = format!("{e}");
        assert!(msg.contains("django__1"), "missing task id: {msg}");
    }

    #[test]
    fn from_io_error_wraps_into_io_variant() {
        let io = std::io::Error::new(std::io::ErrorKind::NotFound, "missing");
        let e: EvalError = io.into();
        assert!(matches!(e, EvalError::Io(_)));
    }

    #[test]
    fn result_alias_compiles() {
        fn ok() -> EvalResult<u32> {
            Ok(1)
        }
        assert_eq!(ok().expect("ok"), 1);
    }
}
