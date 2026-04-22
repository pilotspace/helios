//! Integration test for the Wave-3 policy module (plan 05-03 / ENG-07).
//!
//! RED phase: references `helios_engine::policy::{Policy, Rule, CompiledGlob}`
//! before the module exists. Compilation MUST fail until Task 2 lands.
//!
//! Verifies the `test_permission_deny` acceptance criterion: a real `Policy`
//! with a `deny` glob returns [`HeliosError::PolicyDenied`] through the
//! dispatch pipeline. `dispatch_parallel` converts per-call errors into
//! `ToolResult { is_error: true, output: { "error": "policy denied: .." } }`
//! so the assertion inspects the first result's error string.

use std::sync::Arc;

use helios_core::id::ToolCallId;
use helios_core::tool::ToolCall;
use helios_core::traits::CancellationToken;

use helios_engine::AgentContext;
use helios_engine::Mode;
use helios_engine::dispatch::dispatch_parallel;
use helios_engine::policy::Policy;
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, NoopHookEngine, NoopMemory, NoopModel, NoopSandbox,
    NoopVerifier, NullSinkLocal,
};

fn make_call(name: &str) -> ToolCall {
    ToolCall {
        id: ToolCallId::new(),
        name: name.into(),
        input: serde_json::json!({}),
    }
}

#[tokio::test]
async fn test_permission_deny() {
    // Real Policy with a deny rule on `Bash`. Cascade layer 1 (`deny`) wins;
    // cascade emits `Decision::Deny { DenyReason::PolicyDeny { rule: "Bash" } }`
    // which dispatch maps to `HeliosError::PolicyDenied`.
    let policy = Policy::from_config(
        vec!["Bash".into()],
        Vec::<String>::new(),
        Vec::<String>::new(),
        Mode::Default,
    )
    .expect("compile deny-Bash policy");

    let dispatcher = MockDispatcher::new(
        MockDispatcherConfig::default().with_concurrency_safe(false),
    );

    let ctx = AgentContext::new(
        Arc::new(NoopModel),
        Arc::new(dispatcher),
        Arc::new(policy),
        Arc::new(NoopHookEngine),
        Arc::new(NoopMemory),
        Arc::new(NoopVerifier),
        Arc::new(NullSinkLocal),
        Arc::new(NoopSandbox),
        CancellationToken::new(),
    );

    let results = dispatch_parallel(vec![make_call("Bash")], &ctx)
        .await
        .expect("dispatch_parallel returns Ok with error tool-results");

    assert_eq!(results.len(), 1);
    let r = &results[0];
    assert!(r.is_error, "Bash should be denied: {r:?}");
    let err = r
        .output
        .get("error")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    assert!(
        err.contains("policy denied"),
        "expected PolicyDenied error, got: {err}"
    );
}
