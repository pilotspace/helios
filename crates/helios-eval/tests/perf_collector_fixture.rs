//! Fixture-based tests for [`helios_eval::PerfCollector`].
//!
//! Validates the BENCH-03 / BENCH-04 perf-gate collector against canned
//! criterion `estimates.json` trees checked into
//! `tests/fixtures/criterion/`. The fixtures mirror the on-disk layout
//! criterion writes under `target/criterion/<crate>/<bench>/<case>/new/`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use helios_eval::{PerfCollector, PerfGateResults};

/// Root of the committed criterion fixture tree. Each test copies this tree
/// into a scratch `tempfile::TempDir` so mutations (mtime tweaks, deletions)
/// do not leak between tests.
fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/criterion")
}

/// Recursively copy `src` into `dst`. Small helper — scope is the fixture
/// tree (four files, < 4 KiB each).
fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("mkdir dst");
    for entry in fs::read_dir(src).expect("read_dir src") {
        let entry = entry.expect("entry");
        let ty = entry.file_type().expect("file_type");
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_tree(&from, &to);
        } else {
            fs::copy(&from, &to).expect("copy file");
            filetime::set_file_mtime(&to, filetime::FileTime::now())
                .expect("touch mtime");
        }
    }
}

/// Snapshot the fixture tree into a scratch directory and return its root.
fn stage_fixtures() -> (tempfile::TempDir, PathBuf) {
    let td = tempfile::tempdir().expect("tempdir");
    let root = td.path().to_path_buf();
    copy_tree(&fixture_root(), &root);
    (td, root)
}

#[test]
fn test_perf_collector_parses_all_four_benches() {
    let (_td, root) = stage_fixtures();
    let results: PerfGateResults = PerfCollector::load(&root).expect("collector ok");

    // loop_overhead: mean = 1_420_000 ns → 1.42 ms
    assert!(
        (results.loop_overhead_p50_ms - 1.42).abs() < 1e-9,
        "loop_overhead_p50_ms = {}",
        results.loop_overhead_p50_ms,
    );
    // proxy p99 = mean + 2 * std_dev = (1_420_000 + 400_000) / 1e6 = 1.82 ms
    assert!(
        (results.loop_overhead_p99_ms - 1.82).abs() < 1e-9,
        "loop_overhead_p99_ms = {}",
        results.loop_overhead_p99_ms,
    );
    // recall_latency: mean = 150_000_000 ns → 150 ms
    assert!(
        (results.recall_p99_ms - 150.0).abs() < 1e-9,
        "recall_p99_ms = {}",
        results.recall_p99_ms,
    );
    // consolidation_freshness: mean = 45_000_000_000 ns → 45 s
    assert!(
        (results.consolidation_freshness_s - 45.0).abs() < 1e-9,
        "consolidation_freshness_s = {}",
        results.consolidation_freshness_s,
    );
    // cold_start: mean = 85_000_000 ns → 85 ms
    assert!(
        (results.sandbox_cold_start_p95_ms - 85.0).abs() < 1e-9,
        "sandbox_cold_start_p95_ms = {}",
        results.sandbox_cold_start_p95_ms,
    );

    assert!(
        results.stale_benches.is_empty(),
        "no stale benches expected: {:?}",
        results.stale_benches
    );
    assert!(
        results.missing_benches.is_empty(),
        "no missing benches expected: {:?}",
        results.missing_benches
    );
}

#[test]
fn test_perf_collector_marks_stale_on_old_mtime() {
    let (_td, root) = stage_fixtures();
    let target = root
        .join("helios-engine")
        .join("loop_overhead")
        .join("one_turn_mock_dispatch")
        .join("new")
        .join("estimates.json");
    // 25 h in the past — older than the 24 h staleness threshold.
    let past = SystemTime::now() - std::time::Duration::from_secs(25 * 3600);
    filetime::set_file_mtime(&target, filetime::FileTime::from_system_time(past))
        .expect("set mtime");

    let results = PerfCollector::load(&root).expect("collector ok");
    assert!(
        results
            .stale_benches
            .iter()
            .any(|n| n.contains("loop_overhead")),
        "expected stale loop_overhead, got {:?}",
        results.stale_benches
    );
    // Stale ≠ missing — value still parsed.
    assert!(
        (results.loop_overhead_p50_ms - 1.42).abs() < 1e-9,
        "stale bench should still parse value: {}",
        results.loop_overhead_p50_ms,
    );
}

#[test]
fn test_perf_collector_marks_missing_when_file_absent() {
    let (_td, root) = stage_fixtures();
    let target = root
        .join("helios-sandbox")
        .join("cold_start")
        .join("detect-exec")
        .join("new")
        .join("estimates.json");
    fs::remove_file(&target).expect("remove fixture");

    let results = PerfCollector::load(&root).expect("collector ok");
    assert!(
        results
            .missing_benches
            .iter()
            .any(|n| n.contains("cold_start")),
        "expected missing cold_start, got {:?}",
        results.missing_benches
    );
    assert!(
        results.sandbox_cold_start_p95_ms.is_nan(),
        "missing bench → NaN, got {}",
        results.sandbox_cold_start_p95_ms,
    );
}
