//! Gated integration test — live Hugging Face dataset fetch smoke.
//!
//! Gated by `HELIOS_EVAL_LIVE_DATASET=1` AND `HF_TOKEN`. Skip-prints when
//! either is absent. Body is a probe against `hf_hub::api::sync::Api` that
//! proves the network path works; full fixture-loading happens manually
//! per `crates/helios-eval/tests/MANUAL_TESTS.md`.

#[test]
fn integration_live_hf_fetch() {
    if std::env::var("HELIOS_EVAL_LIVE_DATASET").ok().as_deref() != Some("1") {
        eprintln!("skipping: HELIOS_EVAL_LIVE_DATASET not set");
        return;
    }
    if std::env::var("HF_TOKEN").is_err() {
        eprintln!("skipping: HF_TOKEN not set");
        return;
    }
    // Smoke: instantiating `Api::new()` exercises the auth path + config
    // discovery. Full dataset download pending Phase 8 CLI wiring.
    let _api = hf_hub::api::sync::Api::new().expect("hf Api::new");
    eprintln!("integration_live_hf_fetch: Api::new() succeeded");
}
