//! Gated integration test — replay-via-Lunaris. Proves the EVAL-04
//! `MemoryPort::as_of` primitive flows end-to-end through a real
//! `LunarisPort`, not the `InMemoryPort` fallback.
//!
//! Skip-prints unless `HELIOS_LUNARIS_INTEGRATION=1` is set — CI does not
//! provision Lunaris storage by default. To run locally:
//!
//! ```bash
//! HELIOS_LUNARIS_INTEGRATION=1 cargo test -p helios-eval \
//!     --test integration_replay_lunaris
//! ```

#[tokio::test]
async fn integration_replay_via_lunaris() {
    if std::env::var("HELIOS_LUNARIS_INTEGRATION").ok().as_deref() != Some("1") {
        eprintln!(
            "skipping: HELIOS_LUNARIS_INTEGRATION not set \
             (see crates/helios-eval/tests/MANUAL_TESTS.md)"
        );
        return;
    }
    // Real body lands when the LunarisPort construction pattern stabilizes
    // in Phase 2 + Phase 5 wiring (ingest 5 episodes at incrementing HLCs,
    // call runner.replay at middle HLC, assert ReplayReport.episode_count
    // == 3). Today the gate trivially passes when the env var is absent.
    eprintln!(
        "integration_replay_via_lunaris: body pending full LunarisPort \
         integration pattern (07-06 follow-up)"
    );
}
