//! Integration-test mirror of the per-suite inline fixture-load tests.
//!
//! Redundant with the inline `#[cfg(test)] mod tests` blocks in each
//! suite module, by design — Plan 07-01's `<done>` clause wants these
//! tests to run under both `cargo test -p helios-eval --lib` AND
//! `cargo test -p helios-eval --test unit_suites_load`. Exercises the
//! real `<CARGO_MANIFEST_DIR>/tests/fixtures/<suite>/tasks.jsonl` files.

use std::path::PathBuf;

use helios_eval::suite::{
    BenchmarkSuite, GaiaLevel1, SweBenchPro, TauBenchAirline, TauBenchRetail,
};

fn fixtures_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[tokio::test]
async fn swe_pro_loads_fixture_tasks() {
    let tasks = SweBenchPro::new()
        .load_tasks(&fixtures_root(), None)
        .await
        .expect("load swe-pro");
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[0].id, "django__3432");
}

#[tokio::test]
async fn tau_retail_loads_fixture_tasks() {
    let tasks = TauBenchRetail::new()
        .load_tasks(&fixtures_root(), None)
        .await
        .expect("load tau-retail");
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[1].id, "order_mod__02");
}

#[tokio::test]
async fn tau_airline_loads_fixture_tasks() {
    let tasks = TauBenchAirline::new()
        .load_tasks(&fixtures_root(), None)
        .await
        .expect("load tau-airline");
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].id, "rebook__01");
}

#[tokio::test]
async fn gaia_l1_loads_fixture_tasks() {
    let tasks = GaiaLevel1::new()
        .load_tasks(&fixtures_root(), None)
        .await
        .expect("load gaia-l1");
    assert_eq!(tasks.len(), 2);
    assert_eq!(tasks[0].id, "gaia_l1_01");
}

#[tokio::test]
async fn subset_truncates_fixture_load() {
    let tasks = SweBenchPro::new()
        .load_tasks(&fixtures_root(), Some(1))
        .await
        .expect("load subset");
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].id, "django__3432");
}
