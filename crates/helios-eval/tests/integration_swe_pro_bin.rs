//! Gated integration test — invoke `helios-eval-bin swe-pro --subset 3`
//! via `std::process::Command` and parse stdout as a `Scorecard` JSON.
//!
//! Gated by `HELIOS_SANDBOX_INTEGRATION=1` per plan §Task 2. Skip-prints
//! when the env var is absent so `cargo test -p helios-eval` runs cleanly
//! on dev/CI hosts without KVM.

use std::process::Command;

#[test]
fn integration_swe_pro_subset_3_via_binary() {
    if std::env::var("HELIOS_SANDBOX_INTEGRATION").ok().as_deref() != Some("1") {
        eprintln!(
            "skipping: HELIOS_SANDBOX_INTEGRATION not set \
             (see crates/helios-eval/tests/MANUAL_TESTS.md)"
        );
        return;
    }
    let bin = env!("CARGO_BIN_EXE_helios-eval-bin");
    let out = Command::new(bin)
        .args(["swe-pro", "--subset", "3", "--seed", "42"])
        .output()
        .expect("spawn helios-eval-bin");
    assert!(
        out.status.success(),
        "binary exited non-zero: stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("stdout must be Scorecard JSON");
    assert_eq!(
        json.pointer("/aggregate/total").and_then(|v| v.as_u64()),
        Some(3),
        "expected aggregate.total == 3"
    );
    assert_eq!(
        json.pointer("/per_task")
            .and_then(|v| v.as_array())
            .map(Vec::len),
        Some(3),
        "expected per_task.len() == 3"
    );
}
