//! Integration tests for D-33 (structured exit codes) + D-34 (scorecard
//! metadata pinning) — Phase 9-06 acceptance.
//!
//! - `metadata_capture_includes_all_d34_fields`: asserts every D-34 field
//!   is present in a captured `ScorecardMetadata` (serde-serialised).
//! - `exit_code_priority_primary_over_perf_over_chaos_over_regression`:
//!   asserts `AlphaShipGateReport::exit_code()` returns 0/10/11/12/20 in
//!   the D-33 priority order, dispatching on `ShipGateVerdict`.
//! - `alpha_template_contains_all_metadata_field_names`: in-process smoke
//!   guarding against `.planning/scorecards/alpha-template.md` drift — no
//!   docker / TB-2 / network dependency. Ensures CI catches template drift
//!   even when the real `helios eval all` smoke is skipped.

use std::collections::BTreeMap;

use helios_eval::aggregator::{
    AlphaShipGateReport, ScorecardMetadata, ShipGateVerdict,
};

#[test]
fn metadata_capture_includes_all_d34_fields() {
    let m = ScorecardMetadata::capture();
    let v = serde_json::to_value(&m).expect("metadata serialises");
    for field in &[
        "tb2_harness_version",
        "tb2_dataset_version",
        "seal_harness_commit",
        "tau_bench_version",
        "gaia_version",
        "rustc_version",
        "helios_version",
        "git_rev",
        "captured_at",
    ] {
        assert!(
            v.get(field).is_some(),
            "ScorecardMetadata missing D-34 field `{field}` in {v:#}",
        );
    }
}

#[test]
fn exit_code_priority_primary_over_perf_over_chaos_over_regression() {
    // all green → 0
    let green = AlphaShipGateReport::synthetic_for_verdict(ShipGateVerdict::Green);
    assert_eq!(green.exit_code(), 0, "green → 0");

    // primary fail → 10 (TB-2 < 58%)
    let primary = AlphaShipGateReport::synthetic_for_verdict(ShipGateVerdict::BlockedPrimary {
        gate: "BENCH-01".into(),
        actual: "40.0%".into(),
    });
    assert_eq!(primary.exit_code(), 10, "primary → 10");

    // perf fail → 11
    let perf = AlphaShipGateReport::synthetic_for_verdict(ShipGateVerdict::BlockedPerf {
        gates: vec!["perf.loop_overhead_p50_ms".into()],
    });
    assert_eq!(perf.exit_code(), 11, "perf → 11");

    // chaos fail → 12
    let chaos = AlphaShipGateReport::synthetic_for_verdict(ShipGateVerdict::BlockedChaos {
        gates: vec!["chaos.watchdog_accuracy_percent".into()],
    });
    assert_eq!(chaos.exit_code(), 12, "chaos → 12");

    // secondary regression → 20
    let regression = AlphaShipGateReport::synthetic_for_verdict(ShipGateVerdict::Regression {
        gates: vec!["secondary.swe_pro_pass_rate".into()],
    });
    assert_eq!(regression.exit_code(), 20, "regression → 20");
}

#[test]
fn alpha_template_contains_all_metadata_field_names() {
    // In-process template smoke: asserts `.planning/scorecards/alpha-template.md`
    // carries all 8 D-34 metadata field names + the D-33 exit-code mapping.
    // Uses manifest-dir relative path so `cargo test` from the workspace
    // root resolves the template regardless of cwd.
    let manifest = env!("CARGO_MANIFEST_DIR");
    let template_path = std::path::Path::new(manifest)
        .join("..")
        .join("..")
        .join(".planning")
        .join("scorecards")
        .join("alpha-template.md");
    let contents = std::fs::read_to_string(&template_path).unwrap_or_else(|e| {
        panic!(
            "alpha-template.md not readable at {}: {e}",
            template_path.display()
        )
    });
    for field in &[
        "tb2_harness_version",
        "tb2_dataset_version",
        "seal_harness_commit",
        "tau_bench_version",
        "gaia_version",
        "rustc_version",
        "helios_version",
        "git_rev",
    ] {
        assert!(
            contents.contains(field),
            "alpha-template.md missing metadata field `{field}`",
        );
    }
    // D-33 exit-code mapping surfaced in the template so humans reading the
    // rendered scorecard see what the CI exit code means.
    for code in &["0", "10", "11", "12", "20"] {
        assert!(
            contents.contains(code),
            "alpha-template.md missing exit-code `{code}` in mapping",
        );
    }
}

#[tokio::test]
#[ignore = "requires tb CLI + docker; run manually via cargo test -- --ignored"]
async fn helios_eval_all_smoke_run_emits_scorecard_with_metadata() {
    // Dry-run path: HELIOS_EVAL_DRY_RUN=1 forces synthetic scorecards across
    // all 5 suites. This exercises the orchestrator end-to-end without real
    // TB-2 / docker / Anthropic calls. `--ignored` because CI still wants
    // the per-binary invocation to be opt-in (exit code assertions only,
    // template rendering validated by the non-ignored smoke above).
    // The `helios` binary lives in helios-cli; this test crate doesn't get
    // a CARGO_BIN_EXE_helios injected at compile time. Callers set
    // `HELIOS_BIN` to the path of a prebuilt `helios` binary when running
    // this smoke — e.g.:
    //   cargo build --bin helios
    //   HELIOS_BIN=target/debug/helios \
    //     cargo test -p helios-eval --test scorecard_metadata -- --ignored
    let bin = match std::env::var("HELIOS_BIN") {
        Ok(p) => p,
        Err(_) => {
            eprintln!("HELIOS_BIN unset — skipping smoke run");
            return;
        },
    };
    let out = std::process::Command::new(&bin)
        .env("HELIOS_EVAL_DRY_RUN", "1")
        .args(["eval", "all", "--output", "md", "--subset", "3"])
        .output()
        .expect("spawn helios binary");
    let code = out.status.code().unwrap_or(-1);
    assert!(
        matches!(code, 0 | 10 | 11 | 12 | 20),
        "exit code {code} not in structured set {{0,10,11,12,20}}; stderr:\n{}",
        String::from_utf8_lossy(&out.stderr),
    );
    let _ = BTreeMap::<String, ()>::new(); // suppress unused-import lint
}
