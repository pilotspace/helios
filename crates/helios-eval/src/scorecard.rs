//! `Scorecard` + `CostBreakdown` + `AggregateScore` — emitted per benchmark
//! run, serialized to JSON + Markdown.
//!
//! The runner (07-02) fills `per_task` one row per executed
//! [`BenchmarkTask`](crate::BenchmarkTask); the aggregate is computed from
//! the rows at emit time.

use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::{EvalError, EvalResult, Reproducibility, Risk, TaskScore};

/// Token / USD breakdown. `usd_total = None` signals "pricing unknown for at
/// least one contributing model" — D-28 / N-02: unknown is distinct from
/// `Some(0.0)` (true-zero free-tier, post 07-03 D-33 evidence run).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CostBreakdown {
    /// Prompt-token total.
    pub prompt_tokens: u64,
    /// Completion-token total.
    pub completion_tokens: u64,
    /// Cache-read-token total.
    pub cache_read_tokens: u64,
    /// Cache-creation-token total.
    pub cache_creation_tokens: u64,
    /// USD cost total. `None` when pricing was unavailable for any
    /// contributing [`ModelSpec`](helios_core::model::ModelSpec).
    pub usd_total: Option<f64>,
}

impl CostBreakdown {
    /// Zero-initialized breakdown with `usd_total = Some(0.0)` — use as the
    /// starting value for per-session accumulation. Contrast with
    /// [`CostBreakdown`] returned by `snapshot_for_session` where an
    /// unknown-pricing contributor flips `usd_total` to `None`.
    #[must_use]
    pub fn zero() -> Self {
        Self {
            prompt_tokens: 0,
            completion_tokens: 0,
            cache_read_tokens: 0,
            cache_creation_tokens: 0,
            usd_total: Some(0.0),
        }
    }
}

/// Aggregate suite score — one row computed from every [`TaskScore`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AggregateScore {
    /// Total tasks attempted.
    pub total: u32,
    /// Tasks that passed.
    pub passed: u32,
    /// `passed / total` — persisted alongside `passed` to avoid
    /// re-computing downstream.
    pub pass_rate: f64,
    /// Aggregate cost across every task.
    pub cost: CostBreakdown,
}

/// Full scorecard — JSON-serialized to disk per run and rendered to
/// Markdown by [`Scorecard::render_markdown`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scorecard {
    /// Suite identifier (e.g. `"swe-pro"`).
    pub suite: String,
    /// Reproducibility metadata — seed, model, fingerprints, timestamp.
    pub reproducibility: Reproducibility,
    /// Aggregate pass-rate + cost summary.
    pub aggregate: AggregateScore,
    /// Per-task rows, in run order.
    pub per_task: Vec<TaskScore>,
}

impl Scorecard {
    /// Serialize to pretty-printed JSON. Returned string has a trailing
    /// newline-free shape matching `serde_json::to_string_pretty` — the
    /// binary appends a final `\n` at file-write time.
    pub fn to_json(&self) -> EvalResult<String> {
        serde_json::to_string_pretty(self).map_err(EvalError::from)
    }

    /// Render a human-readable Markdown summary — reproducibility,
    /// aggregate, per-task table. Used by the evidence-run convention
    /// (D-35 — `.helios/evidence/<suite>-<model>-scorecard.md`).
    #[must_use]
    pub fn render_markdown(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "# Scorecard — {}", self.suite);
        let _ = writeln!(out, "\n## Reproducibility\n");
        let _ = writeln!(out, "- rng_seed: {}", self.reproducibility.rng_seed);
        let _ = writeln!(
            out,
            "- lunaris_fingerprint: {}",
            self.reproducibility.lunaris_fingerprint
        );
        let _ = writeln!(
            out,
            "- helios_git_sha: {}",
            self.reproducibility.helios_git_sha
        );
        let _ = writeln!(out, "\n## Aggregate\n");
        let _ = writeln!(out, "- pass_rate: {:.3}", self.aggregate.pass_rate);
        let _ = writeln!(out, "- total: {}", self.aggregate.total);
        let _ = writeln!(out, "- passed: {}", self.aggregate.passed);
        let _ = writeln!(
            out,
            "- usd_total: {}",
            self.aggregate
                .cost
                .usd_total
                .map_or_else(|| "unknown".to_owned(), |v| format!("${v:.4}"))
        );
        let _ = writeln!(out, "\n## Per-task\n");
        let _ = writeln!(out, "| task_id | passed | risk |");
        let _ = writeln!(out, "|---|---|---|");
        for t in &self.per_task {
            let _ = writeln!(
                out,
                "| {} | {} | {:?} |",
                t.task_id, t.passed, t.contamination.risk
            );
        }
        out
    }

    /// Emit after applying strict-no-contamination policy. Returns
    /// [`EvalError::StrictContaminationViolation`] when `strict` is set and
    /// any per-task row reports [`Risk::High`]. Non-strict mode always
    /// returns `Ok(self)`.
    pub fn emit(&self, strict: bool) -> EvalResult<&Self> {
        if strict {
            let highs: Vec<String> = self
                .per_task
                .iter()
                .filter(|t| matches!(t.contamination.risk, Risk::High))
                .map(|t| t.task_id.clone())
                .collect();
            if !highs.is_empty() {
                return Err(EvalError::StrictContaminationViolation {
                    high_risk_tasks: highs,
                });
            }
        }
        Ok(self)
    }
}

#[cfg(test)]
mod tests {
    use super::{AggregateScore, CostBreakdown, Scorecard};
    use crate::{Contamination, Reproducibility, TaskScore};
    use helios_core::id::{HlcStamp, SessionId};
    use helios_core::model::{ModelSpec, Provider};

    fn fixture() -> Scorecard {
        let spec = ModelSpec::Single {
            provider: Provider::Anthropic,
            name: "claude-opus-4-7".into(),
            version: None,
        };
        Scorecard {
            suite: "swe-pro".into(),
            reproducibility: Reproducibility::new_for_test(1729, spec),
            aggregate: AggregateScore {
                total: 1,
                passed: 1,
                pass_rate: 1.0,
                cost: CostBreakdown::zero(),
            },
            per_task: vec![TaskScore {
                task_id: "django__1".into(),
                sid: SessionId::new(),
                start_hlc: HlcStamp::ZERO,
                end_hlc: HlcStamp::from_parts(1000, 0, 0),
                passed: true,
                cost: CostBreakdown::zero(),
                contamination: Contamination::low("synthetic"),
                tb2_image_digest: None,
            }],
        }
    }

    #[test]
    fn cost_breakdown_zero_has_some_zero_usd() {
        let c = CostBreakdown::zero();
        assert_eq!(c.prompt_tokens, 0);
        assert_eq!(c.usd_total, Some(0.0));
    }

    #[test]
    fn markdown_contains_headline_sections() {
        let s = fixture();
        let md = s.render_markdown();
        assert!(md.contains("# Scorecard — swe-pro"), "missing title: {md}");
        assert!(md.contains("## Reproducibility"));
        assert!(md.contains("## Aggregate"));
        assert!(md.contains("## Per-task"));
    }

    #[test]
    fn emit_nonstrict_passes_even_with_high_risk_rows() {
        let mut s = fixture();
        s.per_task[0].contamination = Contamination::high("cutoff");
        s.emit(false).expect("non-strict must pass");
    }
}
