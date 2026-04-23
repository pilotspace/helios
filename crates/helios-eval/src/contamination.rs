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

#[cfg(test)]
mod tests {
    use super::{Contamination, Risk};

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
