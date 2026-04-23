//! Plan 07-00 Task 2 RED tests — exercise Scorecard / Contamination /
//! TaskScore surfaces before the real bodies land. Compiles once Task 2's
//! GREEN step replaces the stub bodies with real structs.

use helios_core::id::{HlcStamp, SessionId};
use helios_core::model::{ModelSpec, Provider};
use helios_eval::{
    AggregateScore, Contamination, CostBreakdown, EvalError, Reproducibility, Risk, Scorecard,
    TaskScore,
};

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
            total: 2,
            passed: 1,
            pass_rate: 0.5,
            cost: CostBreakdown {
                prompt_tokens: 1000,
                completion_tokens: 500,
                cache_read_tokens: 0,
                cache_creation_tokens: 0,
                usd_total: Some(0.01),
            },
        },
        per_task: vec![
            TaskScore {
                task_id: "django__1".into(),
                sid: SessionId::new(),
                start_hlc: HlcStamp::ZERO,
                end_hlc: HlcStamp::from_parts(1000, 0, 0),
                passed: true,
                cost: CostBreakdown::zero(),
                contamination: Contamination::low("synthetic test"),
                tb2_image_digest: None,
            },
            TaskScore {
                task_id: "flask__2".into(),
                sid: SessionId::new(),
                start_hlc: HlcStamp::ZERO,
                end_hlc: HlcStamp::from_parts(2000, 0, 0),
                passed: false,
                cost: CostBreakdown::zero(),
                contamination: Contamination::high("repo cutoff < model cutoff"),
                tb2_image_digest: None,
            },
        ],
    }
}

#[test]
fn serialize_snapshot() {
    insta::assert_json_snapshot!(fixture(), {
        ".per_task[].sid" => "[sid]",
        ".reproducibility.helios_git_sha" => "[sha]",
        ".reproducibility.lunaris_fingerprint" => "[fp]",
        ".reproducibility.cargo_version" => "[cargo]"
    });
}

#[test]
fn contamination_filter() {
    let s = fixture();
    let err = s.emit(true).expect_err("strict mode must reject high-risk");
    match err {
        EvalError::StrictContaminationViolation { high_risk_tasks } => {
            assert_eq!(high_risk_tasks, vec!["flask__2".to_owned()]);
        },
        other => panic!("wrong err: {other:?}"),
    }
    assert!(s.emit(false).is_ok(), "non-strict mode must pass");
    // Risk enum is accessible via re-export.
    let _ = Risk::High;
}

#[test]
fn roundtrip_preserves_metadata() {
    let s = fixture();
    let j = s.to_json().expect("serialize");
    let r: Scorecard = serde_json::from_str(&j).expect("deserialize");
    assert_eq!(s, r);
}
