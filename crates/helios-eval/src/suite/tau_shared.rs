//! Shared helpers for `TauBenchRetail` + `TauBenchAirline`.
//!
//! Both τ-Bench suites score on the same rule: the task passes iff the
//! runner-produced `signals` vector contains a canonical string for every
//! tool call in the task's `expected.tool_calls` array AND the final-state
//! marker `"final_state_matches"`. Hoisted here so Retail + Airline share
//! the code and the same unit test covers both.
//!
//! Landed by 07-01 Task 1 as a stub to keep the mod tree building during
//! the trait-promotion commit; Task 2 fills in `score_tau` + its tests.

use crate::{BenchmarkTask, EvalResult, TaskOutcome};

/// τ-Bench scoring: pass iff the outcome is [`TaskOutcome::Passed`] AND
/// the signals vector contains a canonical `"tool:<name>"` marker for
/// every entry in `task.expected.tool_calls[].name`, plus the
/// `"final_state_matches"` marker.
///
/// Returns `false` for any non-`Passed` outcome.
pub(crate) fn score_tau(task: &BenchmarkTask, outcome: &TaskOutcome) -> EvalResult<bool> {
    let TaskOutcome::Passed { signals } = outcome else {
        return Ok(false);
    };
    let Some(expected) = task.expected.as_object() else {
        return Ok(false);
    };
    let calls = expected
        .get("tool_calls")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|call| {
                    call.get("name")
                        .and_then(|n| n.as_str())
                        .map(|n| format!("tool:{n}"))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let have_final = signals.iter().any(|s| s == "final_state_matches");
    let have_all_calls = calls.iter().all(|c| signals.iter().any(|s| s == c));
    Ok(have_final && have_all_calls)
}

#[cfg(test)]
mod tests {
    use super::score_tau;
    use crate::{BenchmarkTask, TaskMetadata, TaskOutcome};

    fn fixture() -> BenchmarkTask {
        BenchmarkTask {
            id: "tx".into(),
            input: serde_json::json!({}),
            expected: serde_json::json!({
                "tool_calls": [
                    {"name": "lookup_order", "args": {}},
                    {"name": "initiate_return", "args": {}}
                ],
                "final_state": {"return_initiated": true}
            }),
            metadata: TaskMetadata {
                suite: "tau-retail".into(),
                source_revision: None,
                repo_cutoff_date: None,
            },
        }
    }

    #[test]
    fn passes_when_all_calls_and_final_state_present() {
        let out = TaskOutcome::Passed {
            signals: vec![
                "tool:lookup_order".into(),
                "tool:initiate_return".into(),
                "final_state_matches".into(),
            ],
        };
        assert!(score_tau(&fixture(), &out).expect("score"));
    }

    #[test]
    fn fails_when_missing_final_state_marker() {
        let out = TaskOutcome::Passed {
            signals: vec![
                "tool:lookup_order".into(),
                "tool:initiate_return".into(),
            ],
        };
        assert!(!score_tau(&fixture(), &out).expect("score"));
    }

    #[test]
    fn fails_when_missing_tool_call() {
        let out = TaskOutcome::Passed {
            signals: vec!["tool:lookup_order".into(), "final_state_matches".into()],
        };
        assert!(!score_tau(&fixture(), &out).expect("score"));
    }

    #[test]
    fn failed_outcome_never_passes() {
        let out = TaskOutcome::Failed {
            reason: "timeout".into(),
        };
        assert!(!score_tau(&fixture(), &out).expect("score"));
    }
}
