//! Verify-phase artifact + report + outcome types.
//!
//! The Verifier runs after every Act step, consumes [`VerifyArtifacts`]
//! (tool results, produced files, logs), and produces a [`VerifyReport`].
//! [`VerifyOutcome`] is the enum wrapper the Reflect phase pattern-matches on.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::id::{HlcStamp, PlanNodeId, VerifyReportId};
use crate::tool::ToolResult;

/// Bundle of evidence handed to the Verifier after an Act step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
pub struct VerifyArtifacts {
    /// Tool-call results produced during the Act step.
    pub tool_results: Vec<ToolResult>,
    /// Files produced / modified (absolute paths inside the sandbox).
    pub produced_files: Vec<PathBuf>,
    /// Captured log excerpts.
    pub logs: Vec<String>,
}

/// Structured Verifier report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerifyReport {
    /// Unique report identifier (time-sortable).
    pub id: VerifyReportId,
    /// Plan step this report verifies.
    pub step_id: PlanNodeId,
    /// Overall pass flag; redundant with `VerifyOutcome::Pass`, kept because
    /// serde round-trips often drop the outer tag when reports are streamed
    /// to downstream consumers.
    pub passed: bool,
    /// Number of tests that passed.
    pub passed_count: u32,
    /// Number of tests that failed.
    pub failed_count: u32,
    /// Number of tests skipped.
    pub skipped_count: u32,
    /// Short excerpts of failing test output (capped by the Verifier).
    pub failure_excerpts: Vec<String>,
    /// Wall-clock duration of the verify run in milliseconds.
    pub duration_ms: u32,
    /// HLC stamp at which the report was sealed.
    pub hlc: HlcStamp,
    /// Verifier-emitted signals consumed by downstream scorers
    /// (SWE-Bench Pro's `FAIL_TO_PASS`/`PASS_TO_PASS` matcher, τ-bench's
    /// tool-call / final-state predicates, etc.). Empty for verifiers
    /// that do not produce structured signals. `#[serde(default)]` so
    /// older wire payloads keep deserializing after this field lands.
    #[serde(default)]
    pub signals: Vec<String>,
}

/// Verifier outcome — the Reflect phase branches on this.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VerifyOutcome {
    /// All assertions satisfied.
    Pass(VerifyReport),
    /// Verifier ran but found failures.
    Fail(VerifyReport),
    /// Verifier could not run (sandbox crash, toolchain missing, etc.).
    Error {
        /// Free-form reason.
        reason: String,
    },
}

#[cfg(test)]
mod tests {
    use super::{VerifyArtifacts, VerifyOutcome, VerifyReport};
    use crate::id::{HlcStamp, PlanNodeId, VerifyReportId};

    fn sample_report(passed: bool) -> VerifyReport {
        VerifyReport {
            id: VerifyReportId::new(),
            step_id: PlanNodeId::new(),
            passed,
            passed_count: if passed { 5 } else { 0 },
            failed_count: if passed { 0 } else { 3 },
            skipped_count: 0,
            failure_excerpts: vec![],
            duration_ms: 42,
            hlc: HlcStamp::from_parts(1, 0, 0),
            signals: vec![],
        }
    }

    #[test]
    fn test_verify_outcome_discriminants_serde() {
        let pass = VerifyOutcome::Pass(sample_report(true));
        let fail = VerifyOutcome::Fail(sample_report(false));
        let err = VerifyOutcome::Error {
            reason: "toolchain missing".into(),
        };
        for o in [pass, fail, err] {
            let j = serde_json::to_string(&o).expect("serialize VerifyOutcome");
            let back: VerifyOutcome = serde_json::from_str(&j).expect("deserialize VerifyOutcome");
            assert_eq!(o, back);
        }
    }

    #[test]
    fn test_verify_outcome_is_tagged_kind() {
        let pass = VerifyOutcome::Pass(sample_report(true));
        let j = serde_json::to_string(&pass).expect("serialize");
        assert!(j.contains("\"kind\":\"pass\""), "expected kind-tag: {j}");
    }

    #[test]
    fn test_verify_artifacts_default_is_empty() {
        let a = VerifyArtifacts::default();
        assert!(a.tool_results.is_empty());
        assert!(a.produced_files.is_empty());
        assert!(a.logs.is_empty());
    }
}
