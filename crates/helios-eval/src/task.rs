//! `BenchmarkTask` + `TaskMetadata` + `TaskScore` — per-task domain types.
//!
//! Each suite's dataset loader (07-01) hydrates [`BenchmarkTask`]s from
//! JSONL; the runner (07-02) produces a [`TaskScore`] per executed task
//! which accumulates into the scorecard.

use helios_core::id::{HlcStamp, SessionId};
use serde::{Deserialize, Serialize};

use crate::Contamination;
use crate::scorecard::CostBreakdown;

/// One benchmark task — suite-agnostic shape. `input` / `expected` stay
/// free-form JSON so each suite can layer its own per-task semantics on top
/// without a type explosion at the trait layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BenchmarkTask {
    /// Task identifier (suite-local uniqueness — e.g. `"django__3432"`).
    pub id: String,
    /// Task input — interpretation is suite-defined.
    pub input: serde_json::Value,
    /// Expected outcome — interpretation is suite-defined (pass/fail check
    /// lives in the suite's `run_task` impl).
    pub expected: serde_json::Value,
    /// Suite-authored metadata (dataset revision, cutoff, ...).
    pub metadata: TaskMetadata,
}

/// Per-task provenance metadata.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskMetadata {
    /// Suite ID this task belongs to (e.g. `"swe-pro"`).
    pub suite: String,
    /// Dataset revision the task came from (git SHA, HF revision, ...).
    /// `None` for ad-hoc fixtures.
    pub source_revision: Option<String>,
    /// ISO-8601 (`YYYY-MM-DD`) cutoff date for the source repo. Consumed
    /// by the contamination classifier.
    pub repo_cutoff_date: Option<String>,
}

/// Terminal outcome of a benchmark task. The runner does not embed this
/// directly in [`TaskScore`] — it collapses to `passed: bool` + a free-form
/// reason — but 07-01 suite impls return an outcome so the runner can log
/// the reason without losing the signals vector.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TaskOutcome {
    /// Task passed; `signals` records the verifier signals that fired.
    Passed {
        /// Verifier signals (e.g. `["tests_passed", "lint_clean"]`).
        signals: Vec<String>,
    },
    /// Task failed; `signals` carries whatever verifier evidence the
    /// engine produced (so scorers + audit logs see the truth, not a
    /// `vec![]` lie). `reason` is a short human-readable summary.
    Failed {
        /// Verifier signals emitted on the failing run (empty only on
        /// the `--skip-verify` short-circuit).
        signals: Vec<String>,
        /// Human-readable reason.
        reason: String,
    },
    /// Task skipped (dataset-load error, sandbox unavailable, ...).
    Skipped {
        /// Human-readable skip reason.
        reason: String,
    },
}

/// Per-task scorecard row. Written once per successful `EvalRunner::run_task`
/// call; flushed into [`crate::Scorecard::per_task`] at suite-run end.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskScore {
    /// Task identifier (matches [`BenchmarkTask::id`]).
    pub task_id: String,
    /// Session identifier the runner allocated for this task.
    pub sid: SessionId,
    /// HLC stamp at the start of the Plan phase.
    pub start_hlc: HlcStamp,
    /// HLC stamp at end of session — consumed by the replay path
    /// (`EvalRunner::replay`) as the default `as_of` argument.
    pub end_hlc: HlcStamp,
    /// Whether the task passed its verifier.
    pub passed: bool,
    /// Per-task cost breakdown.
    pub cost: CostBreakdown,
    /// Per-task contamination-risk classification.
    pub contamination: Contamination,
    /// Docker image digest recorded by the TB-2 upstream runner for this
    /// task (from `result.json`). `None` for non-TB-2 suites. Serialized
    /// only when `Some` so existing scorecard snapshots stay stable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tb2_image_digest: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{BenchmarkTask, TaskMetadata, TaskOutcome};

    #[test]
    fn benchmark_task_roundtrip() {
        let t = BenchmarkTask {
            id: "ex__1".into(),
            input: serde_json::json!({"q": "x"}),
            expected: serde_json::json!({"a": "y"}),
            metadata: TaskMetadata {
                suite: "swe-pro".into(),
                source_revision: Some("abc123".into()),
                repo_cutoff_date: Some("2024-11-01".into()),
            },
        };
        let j = serde_json::to_string(&t).expect("serialize");
        let back: BenchmarkTask = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(t, back);
    }

    #[test]
    fn task_outcome_tagged_enum_wire_shape() {
        let o = TaskOutcome::Passed {
            signals: vec!["tests_passed".into()],
        };
        let j = serde_json::to_string(&o).expect("serialize");
        assert!(j.contains("\"kind\":\"passed\""), "missing tag: {j}");
        let back: TaskOutcome = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(o, back);
    }

    #[test]
    fn task_metadata_deny_unknown_fields() {
        let hostile =
            r#"{"suite":"swe-pro","source_revision":null,"repo_cutoff_date":null,"evil":1}"#;
        let r: Result<TaskMetadata, _> = serde_json::from_str(hostile);
        assert!(r.is_err(), "unknown field must be rejected");
    }
}
