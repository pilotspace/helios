//! `TauBenchAirline` — τ-Bench airline scenarios.
//!
//! Dataset shape + scoring are identical to [`super::tau_retail`]; the
//! only per-suite difference is the dataset directory. Both suites share
//! [`super::tau_shared::score_tau`].

use std::path::Path;

use async_trait::async_trait;
use helios_core::model::ModelSpec;

use super::{BenchmarkSuite, load_jsonl, tau_shared::score_tau};
use crate::{BenchmarkTask, Contamination, EvalResult, TaskOutcome};

/// τ-Bench Airline suite.
#[derive(Debug, Default)]
pub struct TauBenchAirline;

impl TauBenchAirline {
    /// Construct an empty suite instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl BenchmarkSuite for TauBenchAirline {
    fn id(&self) -> &'static str {
        "tau-airline"
    }

    async fn load_tasks(
        &self,
        root: &Path,
        subset: Option<usize>,
    ) -> EvalResult<Vec<BenchmarkTask>> {
        let path = root.join("tau-airline").join("tasks.jsonl");
        load_jsonl::<BenchmarkTask>(&path, subset).await
    }

    fn score(&self, task: &BenchmarkTask, outcome: &TaskOutcome) -> EvalResult<bool> {
        score_tau(task, outcome)
    }

    fn contamination_risk(&self, _task: &BenchmarkTask, _model: &ModelSpec) -> Contamination {
        Contamination::low("τ-Bench synthetic; no training-cutoff sensitivity")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{BenchmarkSuite, TauBenchAirline};

    fn fixtures_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    #[tokio::test]
    async fn tau_airline_loads_fixture_tasks() {
        let s = TauBenchAirline::new();
        let tasks = s.load_tasks(&fixtures_root(), None).await.expect("load");
        assert_eq!(tasks.len(), 2);
        let ids: Vec<_> = tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["rebook__01", "cancel__02"]);
    }
}
