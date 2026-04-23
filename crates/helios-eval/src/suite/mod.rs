//! Benchmark-suite trait + per-suite module stubs.
//!
//! Plan 07-01 Task 1 promotes the stub trait to its full async surface:
//! `load_tasks` / `score` / `id` / `contamination_risk` (with a default
//! impl). Task 2 fills in the four concrete suite bodies + JSONL
//! fixtures + unit tests.

use std::path::Path;

use async_trait::async_trait;
use helios_core::model::ModelSpec;
use serde::de::DeserializeOwned;

use crate::{BenchmarkTask, Contamination, EvalError, EvalResult, TaskOutcome};

/// `GaiaLevel1` impl module — dataset + scoring.
pub mod gaia_l1;
/// `SweBenchPro` impl module — dataset + scoring.
pub mod swe_pro;
/// `TauBenchAirline` impl module.
pub mod tau_airline;
/// `TauBenchRetail` impl module.
pub mod tau_retail;
/// Shared helpers for the two τ-Bench suites.
pub mod tau_shared;
/// `TerminalBenchTwo` impl module — primary benchmark, Plan 08-5-02 populates.
pub mod tb2;

pub use gaia_l1::GaiaLevel1;
pub use swe_pro::SweBenchPro;
pub use tau_airline::TauBenchAirline;
pub use tau_retail::TauBenchRetail;
pub use tb2::TerminalBenchTwo;

/// Common surface every benchmark suite implements.
///
/// `load_tasks` hydrates a `Vec<BenchmarkTask>` from an on-disk JSONL
/// file rooted at `<root>/<suite-id>/tasks.jsonl`. `score` collapses a
/// per-task [`TaskOutcome`] to pass / fail using suite-specific logic
/// (test-signal containment for SWE-Bench Pro, tool-call + final-state
/// match for τ-Bench, exact-string-match for GAIA).
///
/// `contamination_risk` has a default "insufficient metadata" Low impl so
/// test fixtures and experimental suites can skip overriding it. Real
/// suites (SWE-Bench Pro) delegate to
/// [`crate::contamination::classify_by_cutoff`].
#[async_trait]
pub trait BenchmarkSuite: Send + Sync + 'static {
    /// Stable suite identifier — `"swe-pro"`, `"tau-retail"`,
    /// `"tau-airline"`, `"gaia-l1"`. Written into every scorecard.
    fn id(&self) -> &'static str;

    /// Load benchmark tasks from `<root>/<suite-id>/tasks.jsonl`.
    /// `subset=Some(n)` truncates to the first `n` parsed rows so the
    /// binary's `--subset 3` flag works without touching the on-disk
    /// dataset.
    async fn load_tasks(
        &self,
        root: &Path,
        subset: Option<usize>,
    ) -> EvalResult<Vec<BenchmarkTask>>;

    /// Score one task given the runner-produced outcome. Returns `true`
    /// iff the task passed.
    fn score(&self, task: &BenchmarkTask, outcome: &TaskOutcome) -> EvalResult<bool>;

    /// Classify contamination risk given the model that ran the task.
    /// Default: `Risk::Low` with a "default classifier: insufficient
    /// metadata" reason so suites that don't override still emit a
    /// well-formed record.
    fn contamination_risk(&self, _task: &BenchmarkTask, _model: &ModelSpec) -> Contamination {
        Contamination::low("default classifier: insufficient metadata")
    }
}

/// Shared JSONL loader — each suite calls this with its own row type. One
/// row per line; blank lines skipped. `subset=Some(n)` truncates after `n`
/// parsed rows.
///
/// Fails on non-UTF-8 bytes via [`EvalError::DatasetParse`] with an
/// `ErrorKind::InvalidData` underlying [`std::io::Error`] — wrapped through
/// the `serde_json::Error::io` factory so the variant typing is preserved.
pub(crate) async fn load_jsonl<T: DeserializeOwned>(
    path: &Path,
    subset: Option<usize>,
) -> EvalResult<Vec<T>> {
    let bytes = tokio::fs::read(path).await?;
    let text = std::str::from_utf8(&bytes).map_err(|_| {
        EvalError::DatasetParse(serde_json::Error::io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("non-utf8 JSONL at {}", path.display()),
        )))
    })?;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let row: T = serde_json::from_str(line).map_err(EvalError::from)?;
        out.push(row);
        if let Some(n) = subset
            && out.len() >= n
        {
            break;
        }
    }
    Ok(out)
}
