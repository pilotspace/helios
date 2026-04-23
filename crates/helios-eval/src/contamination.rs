//! Contamination risk taxonomy per OpenAI 2026 SWE-Bench Verified audit
//! methodology (CONTEXT §G / D-18).
//!
//! Each [`TaskScore`](crate::TaskScore) carries a [`Contamination`] record
//! so the scorecard surfaces the risk level + reason. Plan 07-01 lands a
//! default classifier (repo-cutoff vs model-cutoff comparison) on top of
//! this taxonomy.

use serde::{Deserialize, Serialize};

/// Contamination risk bucket. Higher = more suspicious.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    /// Task is unlikely to be in the model's training corpus (repo cutoff
    /// clearly after the declared model cutoff, or synthetic).
    Low,
    /// Task cutoff is ambiguous relative to the model — weak signal.
    Medium,
    /// Task repo/cutoff likely precedes the declared model cutoff —
    /// scorecard caller may exclude this task via
    /// `Scorecard::emit(strict=true)`.
    High,
}

/// Contamination record — a [`Risk`] bucket plus a human-readable rationale.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contamination {
    /// Risk bucket.
    pub risk: Risk,
    /// Classifier-provided rationale. Free-form string; scorecard rendering
    /// surfaces it verbatim.
    pub reason: String,
}

impl Contamination {
    /// Construct a [`Risk::Low`] record with the supplied rationale.
    #[must_use]
    pub fn low(reason: impl Into<String>) -> Self {
        Self {
            risk: Risk::Low,
            reason: reason.into(),
        }
    }

    /// Construct a [`Risk::Medium`] record.
    #[must_use]
    pub fn medium(reason: impl Into<String>) -> Self {
        Self {
            risk: Risk::Medium,
            reason: reason.into(),
        }
    }

    /// Construct a [`Risk::High`] record.
    #[must_use]
    pub fn high(reason: impl Into<String>) -> Self {
        Self {
            risk: Risk::High,
            reason: reason.into(),
        }
    }
}

/// Model training cutoffs as of 2026-04-23 (ISO-8601 `YYYY-MM-DD`).
///
/// Sorted lexically is equivalent to chronologically for well-formed
/// ISO-8601 dates — [`classify_by_cutoff`] relies on this and never calls
/// a real date parser.
///
/// Populated from RESEARCH §6; covers the default two-tier orchestrator's
/// planner + executor models plus the OpenAI defaults. New models appended
/// here on landing; pre-existing rows frozen for reproducibility of past
/// scorecards.
pub const CUTOFFS: &[(&str, &str)] = &[
    ("claude-opus-4-7", "2026-01-15"),
    ("claude-haiku-4-5", "2025-10-01"),
    ("claude-sonnet-4-5", "2025-10-01"),
    ("gpt-5-4", "2025-12-01"),
    ("gpt-5-1", "2025-06-01"),
];

/// Look up a model's training cutoff date in [`CUTOFFS`]. `None` when the
/// model name is not tracked — triggers the "insufficient metadata" Low
/// classification in [`classify_by_cutoff`].
#[must_use]
pub fn model_cutoff(name: &str) -> Option<&'static str> {
    CUTOFFS
        .iter()
        .find_map(|(n, d)| (*n == name).then_some(*d))
}

/// Default per-suite classifier used by `SweBenchPro` (and any suite whose
/// contamination signal is "does the training-data cutoff cover this
/// repo?"):
///
/// - `Risk::High` iff `repo_cutoff < model_cutoff` (ISO-8601 lex).
/// - `Risk::Low` iff `repo_cutoff >= model_cutoff`.
/// - `Risk::Low` ("insufficient metadata") when either side is absent.
///
/// τ-Bench suites synthesize their own state and short-circuit to Low
/// without calling this helper; GAIA overrides to Medium (see suite impl).
#[must_use]
pub fn classify_by_cutoff(repo_cutoff: Option<&str>, model_name: &str) -> Contamination {
    match (repo_cutoff, model_cutoff(model_name)) {
        (Some(repo), Some(model)) if repo < model => {
            Contamination::high(format!("repo cutoff {repo} < model cutoff {model}"))
        },
        (Some(repo), Some(model)) => Contamination::low(format!(
            "repo cutoff {repo} >= model cutoff {model}"
        )),
        _ => Contamination::low("insufficient metadata to classify"),
    }
}

#[cfg(test)]
mod tests {
    use super::{Contamination, Risk, classify_by_cutoff, model_cutoff};

    #[test]
    fn cutoffs_cover_default_models() {
        // Every production default model the two-tier orchestrator
        // composes (CONTEXT D-12 / D-26) MUST have a cutoff row so the
        // classifier never silently falls back to `Risk::Low`
        // "insufficient metadata" on a task whose metadata is present.
        for expected in [
            "claude-opus-4-7",
            "claude-haiku-4-5",
            "claude-sonnet-4-5",
            "gpt-5-4",
            "gpt-5-1",
        ] {
            assert!(
                model_cutoff(expected).is_some(),
                "missing cutoff row for {expected}"
            );
        }
    }

    #[test]
    fn classify_high_when_repo_precedes_model() {
        // repo 2025-01-01 < claude-opus-4-7 cutoff 2026-01-15 → High.
        let c = classify_by_cutoff(Some("2025-01-01"), "claude-opus-4-7");
        assert_eq!(c.risk, Risk::High, "reason: {}", c.reason);
    }

    #[test]
    fn classify_low_when_repo_after_model() {
        // repo 2026-06-01 > claude-opus-4-7 cutoff 2026-01-15 → Low.
        let c = classify_by_cutoff(Some("2026-06-01"), "claude-opus-4-7");
        assert_eq!(c.risk, Risk::Low, "reason: {}", c.reason);
    }

    #[test]
    fn classify_low_when_metadata_missing() {
        assert_eq!(
            classify_by_cutoff(None, "claude-opus-4-7").risk,
            Risk::Low
        );
        assert_eq!(
            classify_by_cutoff(Some("2025-01-01"), "nonexistent-model").risk,
            Risk::Low
        );
    }

    #[test]
    fn risk_roundtrips_lowercase() {
        for r in [Risk::Low, Risk::Medium, Risk::High] {
            let j = serde_json::to_string(&r).expect("serialize");
            let back: Risk = serde_json::from_str(&j).expect("deserialize");
            assert_eq!(r, back);
        }
        assert_eq!(
            serde_json::to_string(&Risk::High).expect("serialize"),
            "\"high\""
        );
    }

    #[test]
    fn contamination_ctors_preserve_reason() {
        assert_eq!(Contamination::low("r1").risk, Risk::Low);
        assert_eq!(Contamination::medium("r2").reason, "r2");
        assert_eq!(Contamination::high("r3").risk, Risk::High);
    }

    #[test]
    fn contamination_roundtrip() {
        let c = Contamination::high("repo cutoff < model cutoff");
        let j = serde_json::to_string(&c).expect("serialize");
        let back: Contamination = serde_json::from_str(&j).expect("deserialize");
        assert_eq!(c, back);
    }
}
