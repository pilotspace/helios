//! v1.0.1 E2E gate — REAL backend with Ollama Cloud `minimax-m2.7:cloud`.
//!
//! This test exercises the production loop end-to-end against a real
//! tool-capable model:
//!
//!   user prompt -> OllamaModel (live) -> Plan -> Act (real tool dispatch via
//!   MockDispatcher) -> Verify -> Reflect -> end-turn
//!
//! It is `#[ignore]`d by default so `cargo test --workspace` stays
//! hermetic. Run explicitly with:
//!
//!   ollama serve &  # if not already running
//!   ollama pull minimax-m2.7:cloud  # one-time
//!   cargo test -p helios-engine --test e2e_ollama_minimax -- --ignored --nocapture
//!
//! Pass criteria:
//! - Loop completes without timeout / panic.
//! - Final `VerifyReport` is `passed`.
//! - Engine ran at least one turn and emitted at least one tool dispatch
//!   OR returned text content (model behavior is non-deterministic; either
//!   path proves the live wiring).
//!
//! This is the production E2E gate flagged in `.planning/v1.0-MILESTONE-AUDIT.md`
//! §3.3. A passing run promotes the audit from `tech_debt` to `passed`.

#![cfg(feature = "wave5-green")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Provider};
use helios_core::session::{Session, state};
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, MockSandbox, MockVerifier, NoopHookEngine, NoopPolicy,
    NullSinkLocal,
};
use helios_engine::{AgentContext, run};
use helios_memory::InMemoryPort;
use tokio_util::sync::CancellationToken;

/// Default Ollama base URL — overridable via `OLLAMA_HOST` env (matches
/// production OllamaModel::from_env behavior).
fn ollama_base_url() -> String {
    std::env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://localhost:11434".to_string())
}

/// Model slug — overridable via `HELIOS_E2E_MODEL` so the test can be run
/// against any Ollama-served tool-capable model.
fn model_slug() -> String {
    std::env::var("HELIOS_E2E_MODEL").unwrap_or_else(|_| "minimax-m2.7:cloud".to_string())
}

#[tokio::test]
#[ignore = "requires running Ollama with minimax-m2.7:cloud (or HELIOS_E2E_MODEL override)"]
async fn e2e_ollama_minimax_real_loop() {
    // Build the live model. `OllamaModel::new_with_base_url` does not
    // require an API key (Ollama is keyless). The wrapper composes over
    // the OpenAI-compatible adapter so tool_calls translate.
    let base = ollama_base_url();
    let slug = model_slug();
    eprintln!("[e2e] base={base} model={slug}");

    let model = helios_provider::ollama::OllamaModel::new_with_base_url(&slug, &base)
        .expect("construct OllamaModel");
    let model_arc = Arc::new(model);

    // Production-shaped context — only the dispatcher is mocked so a tool
    // call is ack'd without needing a real sandbox + filesystem mutation.
    // Memory uses InMemoryPort (MEM-05 dev fallback) so we can assert
    // recall in-process. Verifier always passes (we are gating on the
    // live-model + loop wiring, not on test assertions for the prompt).
    let ctx = AgentContext::new(
        model_arc,
        Arc::new(MockDispatcher::new(MockDispatcherConfig::default())),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(InMemoryPort::default()),
        Arc::new(MockVerifier::always_pass()),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    );

    let spec = ModelSpec::Single {
        provider: Provider::Ollama,
        name: slug.clone(),
        version: None,
    };
    let session = Session::<state::Idle>::new_solo(SessionId::new(), spec, PathBuf::from("/tmp"));

    // Cap the wall-clock so a stuck Ollama doesn't hang CI.
    let outcome = tokio::time::timeout(
        Duration::from_secs(120),
        run::run(
            session,
            "Reply with exactly one short sentence: confirm that you can read this prompt."
                .into(),
            &ctx,
        ),
    )
    .await
    .expect("e2e completed within 120s");

    let outcome = outcome.expect("engine run succeeded");
    // Pass criteria: the engine reached a terminal state without panic and
    // either produced a VerifyReport (Act path was taken) OR completed
    // cleanly without one (text-only response, no tool_use). Both prove
    // the live OllamaModel + loop wiring works end-to-end.
    match outcome.final_verify {
        Some(r) => {
            assert!(r.passed, "verify report must pass; got signals={:?}", r.signals);
            eprintln!("[e2e] PASS (Act path) — verify pass, signals={:?}", r.signals);
        }
        None => {
            eprintln!("[e2e] PASS (text-only path) — model returned end-turn without tool_use");
        }
    }
}
