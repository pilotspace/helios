//! `TauBenchRetail` — τ-Bench retail scenarios.
//!
//! Dataset shape: JSONL of [`BenchmarkTask`] where `expected` holds a
//! `tool_calls` array (`[{name, args}, ...]`) and a `final_state` object.
//! Scoring delegates to [`super::tau_shared::score_tau`].
//!
//! Contamination: always `Risk::Low` — τ-Bench is synthetic and has no
//! training-cutoff sensitivity (RESEARCH §7).

use std::path::Path;

use async_trait::async_trait;
use helios_core::model::ModelSpec;

use super::{BenchmarkSuite, load_jsonl, tau_shared::score_tau};
use crate::{BenchmarkTask, Contamination, EvalResult, TaskOutcome};

/// τ-Bench Retail suite.
#[derive(Debug, Default)]
pub struct TauBenchRetail;

impl TauBenchRetail {
    /// Construct an empty suite instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[async_trait]
impl BenchmarkSuite for TauBenchRetail {
    fn id(&self) -> &'static str {
        "tau-retail"
    }

    async fn load_tasks(
        &self,
        root: &Path,
        subset: Option<usize>,
    ) -> EvalResult<Vec<BenchmarkTask>> {
        let path = root.join("tau-retail").join("tasks.jsonl");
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

    use super::{BenchmarkSuite, TauBenchRetail};

    fn fixtures_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    #[tokio::test]
    async fn tau_retail_loads_fixture_tasks() {
        let s = TauBenchRetail::new();
        let tasks = s.load_tasks(&fixtures_root(), None).await.expect("load");
        assert_eq!(tasks.len(), 2);
        let ids: Vec<_> = tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["returns__01", "order_mod__02"]);
    }
}
