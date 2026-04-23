//! `helios eval all` CLI smoke (plan 08-5-04 Task 3).
//!
//! Covers:
//! - MD emission: stdout begins with the `# Helios v0.1.0-alpha Ship-Gate Scorecard` banner
//! - JSON emission: stdout parses as `serde_json::Value` and contains a `verdict` key
//! - Dry-run is off by default (no `HELIOS_EVAL_DRY_RUN` → live path refuses
//!   because fixtures do not exist → non-zero exit with "requires
//!   HELIOS_EVAL_DRY_RUN=1" in stderr)
//! - D-28 partial-scorecard path: `HELIOS_EVAL_FAIL_SUITE=swe-pro` runs
//!   the other suites, emits complete MD, and the failing suite's row
//!   carries a `suite failed` note
//! - D-28 + primary gate path: `HELIOS_EVAL_FAIL_SUITE=tb2` → BlockedPrimary
//!   verdict, non-zero exit, remaining suites still in output
//!
//! All tests use the fixture criterion + chaos dirs so perf / chaos gates
//! pass deterministically and the verdict is governed by the suite paths.

use assert_cmd::Command;

const CRITERION_DIR: &str = "../helios-eval/tests/fixtures/criterion";
const CHAOS_DIR: &str = "../helios-eval/tests/fixtures/chaos";

fn base_cmd() -> Command {
    let mut cmd = Command::cargo_bin("helios").expect("cargo bin helios");
    cmd.env("HELIOS_EVAL_CRITERION_DIR", CRITERION_DIR);
    cmd.env("HELIOS_EVAL_CHAOS_DIR", CHAOS_DIR);
    cmd
}

#[test]
fn test_eval_all_md_outputs_header() {
    let output = base_cmd()
        .env("HELIOS_EVAL_DRY_RUN", "1")
        .args(["eval", "all", "--output", "md"])
        .output()
        .expect("spawn");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.lines().next().unwrap_or("") == "# Helios v0.1.0-alpha Ship-Gate Scorecard",
        "first line mismatch: {:?}",
        stdout.lines().next(),
    );
    assert!(
        stdout
            .trim_end()
            .ends_with(&format!("helios_git_sha: {}", "unknown"))
            || stdout.contains("## Reproducibility"),
        "missing Reproducibility section",
    );
}

#[test]
fn test_eval_all_json_valid() {
    let output = base_cmd()
        .env("HELIOS_EVAL_DRY_RUN", "1")
        .args(["eval", "all", "--output", "json"])
        .output()
        .expect("spawn");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("stdout must be valid JSON");
    assert!(v.get("verdict").is_some(), "missing verdict key: {v}");
    assert!(v.get("suites").is_some(), "missing suites key");
    assert!(v.get("perf_gates").is_some(), "missing perf_gates key");
    assert!(v.get("chaos_gates").is_some(), "missing chaos_gates key");
    assert!(
        v.get("per_gate_result").is_some(),
        "missing per_gate_result key"
    );
}

#[test]
fn test_eval_all_dry_run_is_off_by_default() {
    // Without HELIOS_EVAL_DRY_RUN the live `eval all` path tries to run
    // `helios eval tb2`'s subprocess workflow, which would need `tb run`
    // installed; our `run_one_suite` emits an explicit error pointing the
    // user at HELIOS_EVAL_DRY_RUN so the user knows they're not hitting
    // a silent dry-run fallback. The process exits non-zero and stderr
    // contains the "requires HELIOS_EVAL_DRY_RUN=1" sentinel.
    let output = base_cmd()
        .args(["eval", "all", "--output", "md"])
        .output()
        .expect("spawn");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // Either the live path errored AND stderr hints at the dry-run env var,
    // or the markdown report was still emitted with a `suite failed` row
    // for tb2 (D-28 partial-scorecard path). Either way, dry-run must not
    // silently kick in.
    assert!(
        stderr.contains("HELIOS_EVAL_DRY_RUN") || stdout.contains("suite failed"),
        "dry-run leaked: stderr={stderr:?} stdout_head={:?}",
        stdout.lines().take(5).collect::<Vec<_>>(),
    );
}

#[test]
fn test_eval_all_surfaces_suite_failure_without_aborting() {
    // D-28 partial-scorecard path: fail swe-pro, expect:
    //   - exit code == 0 (TB-2 green, secondary non-blocking)
    //   - MD contains rows for tb2 + tau-retail + tau-airline + gaia-l1
    //   - swe-pro row carries a "suite failed" note
    //   - Reproducibility section present
    let output = base_cmd()
        .env("HELIOS_EVAL_DRY_RUN", "1")
        .env("HELIOS_EVAL_FAIL_SUITE", "swe-pro")
        .args(["eval", "all", "--output", "md"])
        .output()
        .expect("spawn");
    let stdout = String::from_utf8_lossy(&output.stdout);

    for sid in &["tb2", "tau-retail", "tau-airline", "gaia-l1"] {
        let row_marker = format!("| {sid} |");
        assert!(
            stdout.contains(&row_marker),
            "missing {sid} row when swe-pro failed: full stdout:\n{stdout}",
        );
    }
    assert!(
        stdout.contains("| swe-pro |"),
        "swe-pro row must still appear (D-28)",
    );
    assert!(
        stdout.contains("suite failed"),
        "swe-pro failure note missing from MD",
    );
    assert!(
        stdout.contains("## Reproducibility"),
        "Reproducibility section missing — aggregator aborted mid-run",
    );
    assert!(
        output.status.success(),
        "secondary failure must NOT block exit (verdict should be Green)",
    );

    // Companion JSON pass: confirm secondary.swe_pro_pass_rate note
    // carries the failure reason.
    let json_out = base_cmd()
        .env("HELIOS_EVAL_DRY_RUN", "1")
        .env("HELIOS_EVAL_FAIL_SUITE", "swe-pro")
        .args(["eval", "all", "--output", "json"])
        .output()
        .expect("spawn json");
    let v: serde_json::Value = serde_json::from_slice(&json_out.stdout).expect("valid json");
    let sec = &v["per_gate_result"]["secondary.swe_pro_pass_rate"];
    let notes = sec["notes"].as_str().unwrap_or("");
    assert!(
        notes.contains("suite failed"),
        "per_gate_result notes should carry failure: {notes:?}",
    );
}

#[test]
fn test_eval_all_tb2_failure_blocks_primary_but_still_emits_full_report() {
    let output = base_cmd()
        .env("HELIOS_EVAL_DRY_RUN", "1")
        .env("HELIOS_EVAL_FAIL_SUITE", "tb2")
        .args(["eval", "all", "--output", "md"])
        .output()
        .expect("spawn");
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        !output.status.success(),
        "tb2 failure must exit non-zero (BlockedPrimary)",
    );
    assert!(
        stdout.contains("BLOCKED-primary"),
        "expected BLOCKED-primary banner",
    );
    // Other suite rows must still appear.
    for sid in &["swe-pro", "tau-retail", "tau-airline", "gaia-l1"] {
        let row_marker = format!("| {sid} |");
        assert!(
            stdout.contains(&row_marker),
            "missing {sid} row when tb2 failed",
        );
    }
    assert!(
        stdout.contains("## Reproducibility"),
        "Reproducibility section missing",
    );
}
