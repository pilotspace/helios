//! `GaiaLevel1` — GAIA Level 1 (single-hop reasoning + attached file).
//!
//! - Dataset shape: JSONL of [`BenchmarkTask`] where `input` carries
//!   `question: String` + `files: [String]` (relative paths to
//!   attachments the agent is allowed to read) and `expected` carries
//!   `final_answer: String`. Scoring is exact-string-match on the first
//!   signal emitted by the runner.
//! - Path-traversal guard: [`GaiaLevel1::validate`] rejects any task
//!   whose `files[]` list contains a `..` segment — attachments are
//!   sandbox-scoped and must not escape the task's working directory.
//! - Contamination: always `Risk::Medium` — GAIA L1 tasks were
//!   published 2024, providers may have ingested them (RESEARCH §7).

use std::path::Path;

use async_trait::async_trait;
use helios_core::model::ModelSpec;

use super::{BenchmarkSuite, load_jsonl};
use crate::{BenchmarkTask, Contamination, EvalError, EvalResult, TaskOutcome};

/// GAIA Level 1 suite. Levels 2 / 3 deferred to v0.2.0+.
#[derive(Debug, Default)]
pub struct GaiaLevel1;

impl GaiaLevel1 {
    /// Construct an empty suite instance.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Reject tasks whose `input.files` array contains a path-traversal
    /// segment (`..`). Called by `run_task` before any filesystem read
    /// is attempted. Kept as an associated fn (not a method) so callers
    /// can run it without a `&self` receiver.
    pub fn validate(task: &BenchmarkTask) -> EvalResult<()> {
        let Some(input) = task.input.as_object() else {
            return Ok(()); // empty input is fine — question-only tasks exist.
        };
        let Some(files) = input.get("files").and_then(|v| v.as_array()) else {
            return Ok(());
        };
        for f in files {
            if let Some(s) = f.as_str()
                && s.split(['/', '\\']).any(|seg| seg == "..")
            {
                return Err(EvalError::DatasetParse(serde_json::Error::io(
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("GAIA task {} contains path-traversal file {s:?}", task.id),
                    ),
                )));
            }
        }
        Ok(())
    }
}

#[async_trait]
impl BenchmarkSuite for GaiaLevel1 {
    fn id(&self) -> &'static str {
        "gaia-l1"
    }

    async fn load_tasks(
        &self,
        root: &Path,
        subset: Option<usize>,
    ) -> EvalResult<Vec<BenchmarkTask>> {
        let path = root.join("gaia-l1").join("tasks.jsonl");
        load_jsonl::<BenchmarkTask>(&path, subset).await
    }

    fn score(&self, task: &BenchmarkTask, outcome: &TaskOutcome) -> EvalResult<bool> {
        let TaskOutcome::Passed { signals } = outcome else {
            return Ok(false);
        };
        let Some(expected) = task
            .expected
            .as_object()
            .and_then(|o| o.get("final_answer"))
            .and_then(|v| v.as_str())
        else {
            return Ok(false);
        };
        Ok(signals.first().map(|s| s.as_str()) == Some(expected))
    }

    fn contamination_risk(&self, _task: &BenchmarkTask, _model: &ModelSpec) -> Contamination {
        Contamination::medium("GAIA L1 published 2024; partial provider training exposure likely")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{BenchmarkSuite, GaiaLevel1};
    use crate::{BenchmarkTask, TaskMetadata, TaskOutcome};

    fn fixtures_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    #[tokio::test]
    async fn gaia_l1_loads_fixture_tasks() {
        let s = GaiaLevel1::new();
        let tasks = s.load_tasks(&fixtures_root(), None).await.expect("load");
        assert_eq!(tasks.len(), 2);
        let ids: Vec<_> = tasks.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, vec!["gaia_l1_01", "gaia_l1_02"]);
    }

    #[test]
    fn validate_rejects_path_traversal() {
        let task = BenchmarkTask {
            id: "bad".into(),
            input: serde_json::json!({"question": "x", "files": ["../etc/passwd"]}),
            expected: serde_json::json!({"final_answer": "z"}),
            metadata: TaskMetadata {
                suite: "gaia-l1".into(),
                source_revision: None,
                repo_cutoff_date: None,
            },
        };
        let err = GaiaLevel1::validate(&task).expect_err("must reject traversal");
        let msg = format!("{err}");
        assert!(msg.contains("traversal"), "message: {msg}");
    }

    #[test]
    fn validate_accepts_simple_filenames() {
        let task = BenchmarkTask {
            id: "ok".into(),
            input: serde_json::json!({"question": "x", "files": ["attached.txt"]}),
            expected: serde_json::json!({"final_answer": "z"}),
            metadata: TaskMetadata {
                suite: "gaia-l1".into(),
                source_revision: None,
                repo_cutoff_date: None,
            },
        };
        GaiaLevel1::validate(&task).expect("ok");
    }

    #[test]
    fn gaia_score_exact_match() {
        let task = BenchmarkTask {
            id: "t".into(),
            input: serde_json::json!({"question": "x", "files": []}),
            expected: serde_json::json!({"final_answer": "391"}),
            metadata: TaskMetadata {
                suite: "gaia-l1".into(),
                source_revision: None,
                repo_cutoff_date: None,
            },
        };
        assert!(
            GaiaLevel1
                .score(
                    &task,
                    &TaskOutcome::Passed {
                        signals: vec!["391".into()]
                    }
                )
                .expect("score")
        );
        assert!(
            !GaiaLevel1
                .score(
                    &task,
                    &TaskOutcome::Passed {
                        signals: vec!["390".into()]
                    }
                )
                .expect("score")
        );
    }
}
