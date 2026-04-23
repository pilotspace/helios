//! `SweBenchPro` — Scale SEAL standardized SWE-Bench Pro target.
//!
//! - Dataset shape: JSONL of [`BenchmarkTask`] where `expected` is an
//!   object with two arrays of test-identifier strings:
//!   `FAIL_TO_PASS` (tests that failed on the base commit and must pass
//!   after the patch) + `PASS_TO_PASS` (tests that passed on base and
//!   must still pass). A task passes iff the runner-produced `signals`
//!   vector contains every entry from both arrays.
//! - Contamination: per-task via
//!   [`crate::contamination::classify_by_cutoff`] — compares the task's
//!   `repo_cutoff_date` against the model's declared training cutoff
//!   (RESEARCH §6 table landed in [`crate::contamination::CUTOFFS`]).

use std::path::Path;

use async_trait::async_trait;
use helios_core::model::ModelSpec;

use super::{BenchmarkSuite, load_jsonl};
use crate::contamination::classify_by_cutoff;
use crate::{BenchmarkTask, Contamination, EvalResult, TaskOutcome};

/// SWE-Bench Pro suite — Scale SEAL scoring target.
#[derive(Debug, Default)]
pub struct SweBenchPro;

impl SweBenchPro {
    /// Construct an empty suite instance. Runtime state lives on
    /// `EvalRunner` — not on the suite.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// Pick the model name string the classifier compares against
/// [`crate::contamination::CUTOFFS`]. For a [`ModelSpec::TwoTier`] spec,
/// we pick the **planner** tier — contamination decisions key on the
/// strongest tier in the composition.
fn cutoff_key(model: &ModelSpec) -> &str {
    match model {
        ModelSpec::Single { name, .. } => name.as_str(),
        ModelSpec::TwoTier { planner, .. } => match planner.as_ref() {
            ModelSpec::Single { name, .. } => name.as_str(),
            // Nested two-tier (should not happen in v1): conservative
            // "" → classify_by_cutoff returns Low "insufficient metadata".
            ModelSpec::TwoTier { .. } => "",
        },
    }
}

#[async_trait]
impl BenchmarkSuite for SweBenchPro {
    fn id(&self) -> &'static str {
        "swe-pro"
    }

    async fn load_tasks(
        &self,
        root: &Path,
        subset: Option<usize>,
    ) -> EvalResult<Vec<BenchmarkTask>> {
        let path = root.join("swe-pro").join("tasks.jsonl");
        load_jsonl::<BenchmarkTask>(&path, subset).await
    }

    fn score(&self, task: &BenchmarkTask, outcome: &TaskOutcome) -> EvalResult<bool> {
        let TaskOutcome::Passed { signals } = outcome else {
            return Ok(false);
        };
        let Some(expected) = task.expected.as_object() else {
            return Ok(false);
        };
        let extract = |key: &str| -> Vec<String> {
            expected
                .get(key)
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut required = extract("FAIL_TO_PASS");
        required.extend(extract("PASS_TO_PASS"));
        Ok(required.iter().all(|r| signals.iter().any(|s| s == r)))
    }

    fn contamination_risk(&self, task: &BenchmarkTask, model: &ModelSpec) -> Contamination {
        classify_by_cutoff(task.metadata.repo_cutoff_date.as_deref(), cutoff_key(model))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use helios_core::model::{ModelSpec, Provider};

    use super::{BenchmarkSuite, SweBenchPro};
    use crate::{BenchmarkTask, Risk, TaskMetadata, TaskOutcome};

    fn fixtures_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    #[tokio::test]
    async fn swe_pro_loads_fixture_tasks() {
        let s = SweBenchPro::new();
        let tasks = s
            .load_tasks(&fixtures_root(), None)
            .await
            .expect("load fixture tasks");
        assert_eq!(
            tasks.len(),
            3,
            "expected 3 fixture tasks, got {}",
            tasks.len()
        );
        let ids: Vec<_> = tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["django__3432", "flask__5001", "requests__6789"]);
    }

    #[tokio::test]
    async fn swe_pro_subset_truncates() {
        let s = SweBenchPro::new();
        let tasks = s.load_tasks(&fixtures_root(), Some(2)).await.expect("load");
        assert_eq!(tasks.len(), 2);
    }

    #[test]
    fn swe_pro_contamination_classifier_expected_risk() {
        // repo 2025-01-01 < opus-4-7 cutoff 2026-01-15 ⇒ High.
        let task = BenchmarkTask {
            id: "x".into(),
            input: serde_json::json!({}),
            expected: serde_json::json!({}),
            metadata: TaskMetadata {
                suite: "swe-pro".into(),
                source_revision: None,
                repo_cutoff_date: Some("2025-01-01".into()),
            },
        };
        let model = ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        };
        assert_eq!(
            SweBenchPro.contamination_risk(&task, &model).risk,
            Risk::High
        );
    }

    #[test]
    fn swe_pro_score_requires_all_fail_and_pass_to_pass_signals() {
        let task = BenchmarkTask {
            id: "x".into(),
            input: serde_json::json!({}),
            expected: serde_json::json!({
                "FAIL_TO_PASS": ["tests::t_fail_to_pass"],
                "PASS_TO_PASS": ["tests::t_pass_to_pass"],
            }),
            metadata: TaskMetadata {
                suite: "swe-pro".into(),
                source_revision: None,
                repo_cutoff_date: None,
            },
        };
        let pass = TaskOutcome::Passed {
            signals: vec![
                "tests::t_fail_to_pass".into(),
                "tests::t_pass_to_pass".into(),
            ],
        };
        assert!(SweBenchPro.score(&task, &pass).expect("score"));

        let missing_pass = TaskOutcome::Passed {
            signals: vec!["tests::t_fail_to_pass".into()],
        };
        assert!(!SweBenchPro.score(&task, &missing_pass).expect("score"));

        let failed = TaskOutcome::Failed {
            signals: vec![],
            reason: "x".into(),
        };
        assert!(!SweBenchPro.score(&task, &failed).expect("score"));
    }
}
