//! Fixture-driven integration tests for [`helios_eval::ChaosCollector`].
//!
//! The fixture lives at `tests/fixtures/chaos/<ts>/report.json` and is
//! parsed by the passive reader exactly the way production
//! `target/helios-chaos/<ts>/report.json` is parsed. Plan 08-5-03 task 3.

use std::fs;
use std::path::{Path, PathBuf};

use helios_eval::ChaosCollector;

/// Copy the checked-in fixture tree into a tempdir so the test is free
/// of mtime-freshness risk (git checkout mtimes could drift older than
/// the 7-day horizon on CI caches).
fn stage_fixture(src: &Path) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dst = tmp.path();

    for entry in fs::read_dir(src).expect("read fixtures") {
        let entry = entry.expect("entry");
        if !entry.file_type().expect("file_type").is_dir() {
            continue;
        }
        let run_name = entry.file_name();
        let dst_run = dst.join(&run_name);
        fs::create_dir_all(&dst_run).expect("mkdir run");
        for f in fs::read_dir(entry.path()).expect("read run") {
            let f = f.expect("entry");
            let data = fs::read(f.path()).expect("read report");
            fs::write(dst_run.join(f.file_name()), data).expect("write report");
        }
    }

    tmp
}

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("chaos")
}

#[test]
fn test_chaos_collector_parses_watchdog_report() {
    let staged = stage_fixture(&fixture_root());
    let results = ChaosCollector::load(staged.path()).expect("load ok");
    assert_eq!(results.watchdog_accuracy_percent, 100.0);
    assert!(!results.watchdog_skipped);
}

#[test]
fn test_chaos_collector_marks_missing_when_subagent_absent() {
    // Stage only the watchdog directory.
    let tmp = tempfile::tempdir().expect("tempdir");
    let run = tmp.path().join("20260423T120000Z");
    fs::create_dir_all(&run).expect("mkdir");
    let src = fixture_root().join("20260423T120000Z").join("report.json");
    let data = fs::read(&src).expect("read src");
    fs::write(run.join("report.json"), data).expect("write");

    let results = ChaosCollector::load(tmp.path()).expect("load ok");
    assert_eq!(results.watchdog_accuracy_percent, 100.0);
    assert!(results.subagent_isolation_accuracy_percent.is_nan());
    assert_eq!(
        results.missing_runs,
        vec!["subagent_oom".to_string()],
        "subagent_oom should be the only missing run"
    );
}

#[test]
fn test_chaos_collector_honors_skipped_flag() {
    // Write a macOS-skip subagent report into a tempdir; assert the
    // collector surfaces `subagent_skipped=true`.
    let tmp = tempfile::tempdir().expect("tempdir");
    let run = tmp.path().join("20260423T130000Z");
    fs::create_dir_all(&run).expect("mkdir");
    fs::write(
        run.join("report.json"),
        r#"{"suite":"subagent_oom","run_count":0,"failures":[],
            "accuracy_percent":100.0,"platform":"macos","duration_s":0.0,
            "skipped":true}"#,
    )
    .expect("write");

    let results = ChaosCollector::load(tmp.path()).expect("load ok");
    assert!(results.subagent_skipped, "skipped flag must propagate");
    assert_eq!(results.subagent_isolation_accuracy_percent, 100.0);
    assert!(
        results
            .missing_runs
            .contains(&"stream_watchdog".to_string())
    );
}

#[test]
fn test_chaos_collector_loads_both_from_fixture() {
    let staged = stage_fixture(&fixture_root());
    let results = ChaosCollector::load(staged.path()).expect("load ok");
    assert_eq!(results.watchdog_accuracy_percent, 100.0);
    assert_eq!(results.subagent_isolation_accuracy_percent, 100.0);
    assert!(
        results.missing_runs.is_empty(),
        "no runs should be missing; got {:?}",
        results.missing_runs
    );
}
