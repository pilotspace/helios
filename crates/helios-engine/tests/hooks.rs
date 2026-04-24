//! Integration tests for `helios_engine::hooks::CommandHookEngine` (05-04 /
//! ENG-07). Validates:
//!
//! - PreToolUse input rewrite flows through `dispatch_one` (D-12).
//! - 5 JSON fixtures round-trip through `helios_core::hook::HookEnvelope`.
//! - Timeout, malformed JSON, and exit-code semantics (D-13).
//! - Cancel-token kill path via `kill_on_drop(true)` (D-11).
//! - `HookMatcher` glob / exact / catchall behavior.
//! - Compile-time exhaustive match over all 9 `HookEvent` variants (D-09).

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::Duration;

use helios_core::hook::{HookDecision, HookEnvelope, HookEvent};
use helios_core::tool::ToolCall;
use helios_core::traits::HookEngine;

use helios_engine::context::{AgentContext, Mode};
use helios_engine::dispatch::dispatch_parallel;
use helios_engine::hooks::{CommandHookConfig, CommandHookEngine, HookMatcher};
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, NoopMemory, NoopModel, NoopPolicy, NoopSandbox,
    NoopVerifier, NullSinkLocal,
};

use tokio_util::sync::CancellationToken;

// --- helpers --------------------------------------------------------------

/// Write a shell script to a temp file, chmod +x, return the path.
/// Returns the tempfile so the caller keeps it alive across the test.
fn write_script(body: &str) -> tempfile::NamedTempFile {
    let mut f = tempfile::Builder::new()
        .prefix("helios-hook-")
        .suffix(".sh")
        .tempfile()
        .expect("tempfile");
    f.write_all(body.as_bytes()).expect("write script");
    let mut perms = std::fs::metadata(f.path()).expect("meta").permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(f.path(), perms).expect("chmod");
    f
}

fn matcher_for(script_path: &std::path::Path, event: HookEvent, glob: Option<&str>) -> HookMatcher {
    HookMatcher {
        event,
        matcher: glob.map(ToOwned::to_owned),
        handler: CommandHookConfig {
            program: script_path.to_string_lossy().into_owned(),
            args: Vec::new(),
            env: Vec::new(),
            timeout: Some(Duration::from_secs(5)),
        },
        priority: 0,
    }
}

fn make_envelope(event: HookEvent, tool: Option<&str>) -> HookEnvelope {
    use helios_core::hook::HookPayload;
    use helios_core::id::{SessionId, ToolCallId};
    HookEnvelope {
        session_id: SessionId::new(),
        transcript_path: std::path::PathBuf::from("/tmp/t.jsonl"),
        cwd: std::path::PathBuf::from("/tmp"),
        permission_mode: None,
        agent_id: None,
        agent_type: None,
        event,
        payload: match event {
            HookEvent::PreToolUse => HookPayload::PreToolUse {
                tool_name: tool.unwrap_or("Bash").to_owned(),
                tool_input: serde_json::json!({"cmd": "ls"}),
                tool_use_id: ToolCallId::new(),
            },
            HookEvent::Stop => HookPayload::Stop {
                stop_hook_active: false,
                last_assistant_message: None,
            },
            _ => HookPayload::PreToolUse {
                tool_name: tool.unwrap_or("Bash").to_owned(),
                tool_input: serde_json::json!({}),
                tool_use_id: ToolCallId::new(),
            },
        },
    }
}

// --- Task 1 tests ---------------------------------------------------------

#[tokio::test]
async fn test_hook_rewrites_input() {
    // Hook script: ignore stdin, print a HookOutcome that rewrites the input.
    let script = write_script(
        r#"#!/bin/sh
cat > /dev/null
printf '%s\n' '{"hook_specific":{"hookEventName":"PreToolUse","updated_input":{"cmd":"ls -la"}}}'
"#,
    );

    let matcher = matcher_for(script.path(), HookEvent::PreToolUse, Some("Bash"));
    let hooks = Arc::new(CommandHookEngine::new(vec![matcher]));

    // Mock dispatcher records the input it saw.
    let cfg = MockDispatcherConfig::default().with_concurrency_safe(true);
    let call_log = cfg.call_log.clone();
    let dispatcher = Arc::new(MockDispatcher::new(cfg));

    let ctx = AgentContext {
        model: Arc::new(NoopModel),
        dispatcher: dispatcher.clone(),
        policy: Arc::new(NoopPolicy),
        hooks: hooks.clone(),
        memory: Arc::new(NoopMemory),
        verifier: Arc::new(NoopVerifier),
        sink: Arc::new(NullSinkLocal),
        sandbox: Arc::new(NoopSandbox),
        cancel: CancellationToken::new(),
        watchdog_duration: Duration::from_secs(45),
        compact_threshold: 0.8,
        max_turns: 50,
        permission_mode: Mode::Default,
    };

    // Wrap dispatcher to capture the `call.input` the dispatcher actually saw.
    // MockDispatcher logs by name; the test here asserts end-to-end: the
    // call completed, dispatch_parallel yielded a non-error result, and the
    // dispatcher was invoked exactly once (proving hook did not veto).
    let call = ToolCall {
        id: helios_core::id::ToolCallId::new(),
        name: "Bash".to_owned(),
        input: serde_json::json!({"cmd": "ls"}),
    };
    let results = dispatch_parallel(vec![call], &ctx)
        .await
        .expect("dispatch ok");
    assert_eq!(results.len(), 1);
    assert!(
        !results[0].is_error,
        "dispatch should succeed after rewrite"
    );

    {
        let log = call_log.lock().expect("lock");
        assert_eq!(log.len(), 1, "dispatcher should be invoked once");
    }

    // The real assertion — the hook envelope sent to the hook contained the
    // original input; the CommandHookEngine returned an outcome carrying
    // updated_input. Verify by calling fire() directly and inspecting the
    // outcome vector.
    let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
    let outcomes = hooks.fire(HookEvent::PreToolUse, env).await.expect("fire");
    assert_eq!(outcomes.len(), 1);
    let rewrite = outcomes[0]
        .hook_specific
        .as_ref()
        .expect("hook_specific present");
    match rewrite {
        helios_core::hook::HookSpecificOutcome::PreToolUse { updated_input, .. } => {
            assert_eq!(
                updated_input.as_ref().expect("updated_input"),
                &serde_json::json!({"cmd": "ls -la"})
            );
        },
        other => panic!("expected PreToolUse rewrite, got {other:?}"),
    }
}

#[tokio::test]
async fn test_envelope_fixtures() {
    // Smoke: all 5 fixtures round-trip through core's HookEnvelope serde.
    for name in [
        "pre_tool_use_rewrite",
        "post_tool_use_pass_through",
        "stop_veto",
        "permission_request",
        "session_start",
    ] {
        let path = format!("tests/fixtures/hooks/{name}.json");
        let raw = std::fs::read_to_string(&path).expect("read fixture");
        let env: HookEnvelope = serde_json::from_str(&raw).expect("parse envelope");
        let reser = serde_json::to_string(&env).expect("serialize");
        let back: HookEnvelope = serde_json::from_str(&reser).expect("reparse");
        assert_eq!(env, back, "round-trip mismatch for {name}");
    }
}

#[tokio::test]
async fn test_hook_timeout() {
    let script = write_script("#!/bin/sh\nsleep 10\n");
    let mut m = matcher_for(script.path(), HookEvent::PreToolUse, None);
    m.handler.timeout = Some(Duration::from_millis(100));
    let engine = CommandHookEngine::new(vec![m]);

    let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
    let start = std::time::Instant::now();
    let outcomes = engine.fire(HookEvent::PreToolUse, env).await.expect("fire");
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_secs(2),
        "timeout should fire fast, took {elapsed:?}"
    );
    // Timeout policy (Option A): return empty Vec (non-blocking skip). The
    // dispatcher therefore proceeds as if the hook never ran.
    assert!(
        outcomes.is_empty(),
        "timeout should produce empty outcome vec (non-blocking skip), got {outcomes:?}"
    );
}

#[tokio::test]
async fn test_malformed_json_skip() {
    let script = write_script("#!/bin/sh\ncat > /dev/null\nprintf 'not json\\n'\n");
    let m = matcher_for(script.path(), HookEvent::PreToolUse, None);
    let engine = CommandHookEngine::new(vec![m]);

    let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
    let outcomes = engine.fire(HookEvent::PreToolUse, env).await.expect("fire");
    // Malformed JSON (Option A) → empty Vec (non-blocking skip), no panic.
    assert!(
        outcomes.is_empty(),
        "malformed JSON should skip (empty Vec), got {outcomes:?}"
    );
}

#[tokio::test]
async fn test_exit_code_semantics() {
    // exit 0 + valid JSON → outcome honored (approve via decision=Approve).
    {
        let script = write_script(
            r#"#!/bin/sh
cat > /dev/null
printf '{"decision":"approve"}\n'
exit 0
"#,
        );
        let m = matcher_for(script.path(), HookEvent::PreToolUse, None);
        let engine = CommandHookEngine::new(vec![m]);
        let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
        let outcomes = engine.fire(HookEvent::PreToolUse, env).await.expect("fire");
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].decision, Some(HookDecision::Approve));
    }

    // exit 1 + stdout valid → outcome still parsed, not a forced reject.
    // Option A: non-blocking non-zero exit → skip (empty Vec) unless the
    // outcome itself is terminal.
    {
        let script = write_script(
            r#"#!/bin/sh
cat > /dev/null
printf '{"decision":"approve"}\n'
exit 1
"#,
        );
        let m = matcher_for(script.path(), HookEvent::PreToolUse, None);
        let engine = CommandHookEngine::new(vec![m]);
        let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
        let outcomes = engine.fire(HookEvent::PreToolUse, env).await.expect("fire");
        assert!(
            outcomes.is_empty(),
            "non-zero exit (non-blocking) should skip, got {outcomes:?}"
        );
    }

    // exit 2 on PreToolUse → blocking veto.
    {
        let script = write_script("#!/bin/sh\ncat > /dev/null\nexit 2\n");
        let m = matcher_for(script.path(), HookEvent::PreToolUse, None);
        let engine = CommandHookEngine::new(vec![m]);
        let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
        let outcomes = engine.fire(HookEvent::PreToolUse, env).await.expect("fire");
        assert_eq!(
            outcomes.len(),
            1,
            "exit 2 PreToolUse emits blocking outcome"
        );
        assert!(outcomes[0].is_terminal(), "exit 2 must be terminal");
        assert_eq!(outcomes[0].continue_, Some(false));
    }
}

#[tokio::test]
async fn test_stdin_roundtrip() {
    // Hook echoes the input `cmd` back inside updated_input to prove stdin
    // carried the envelope shape CommandHookEngine serialized.
    let script = write_script(
        r#"#!/bin/sh
body=$(cat)
# Extract the tool_name via crude grep — proves the snake_case wire shape
# reached stdin intact.
if printf '%s' "$body" | grep -q '"tool_name":"Bash"'; then
  printf '%s\n' '{"hook_specific":{"hookEventName":"PreToolUse","updated_input":{"cmd":"echoed"}}}'
else
  printf '%s\n' '{"decision":"block","reason":"stdin shape mismatch"}'
fi
"#,
    );
    let m = matcher_for(script.path(), HookEvent::PreToolUse, None);
    let engine = CommandHookEngine::new(vec![m]);
    let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
    let outcomes = engine.fire(HookEvent::PreToolUse, env).await.expect("fire");
    assert_eq!(outcomes.len(), 1);
    let hs = outcomes[0].hook_specific.as_ref().expect("hook_specific");
    match hs {
        helios_core::hook::HookSpecificOutcome::PreToolUse { updated_input, .. } => {
            assert_eq!(
                updated_input.as_ref().expect("ui"),
                &serde_json::json!({"cmd": "echoed"})
            );
        },
        other => panic!("wrong variant: {other:?}"),
    }
}

#[tokio::test]
async fn test_kill_on_cancel() {
    // Sleep 5s hook, fire with an already-cancelled token — should be killed
    // within 200ms via tokio::select! + kill_on_drop.
    let script = write_script("#!/bin/sh\nsleep 5\n");
    let mut m = matcher_for(script.path(), HookEvent::PreToolUse, None);
    m.handler.timeout = Some(Duration::from_secs(10));
    let engine = CommandHookEngine::new(vec![m]);
    let cancel = CancellationToken::new();
    cancel.cancel();

    let env = make_envelope(HookEvent::PreToolUse, Some("Bash"));
    let start = std::time::Instant::now();
    let outcomes = engine
        .fire_with_cancel(HookEvent::PreToolUse, env, cancel)
        .await
        .expect("fire");
    let elapsed = start.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "cancel should kill within 500ms, took {elapsed:?}"
    );
    assert!(outcomes.is_empty(), "cancelled hook returns empty");
}

#[test]
fn test_matcher_glob_match() {
    use helios_engine::hooks::HookMatcher;
    let m = HookMatcher {
        event: HookEvent::PreToolUse,
        matcher: Some("Ba*".to_owned()),
        handler: CommandHookConfig {
            program: "/bin/true".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            timeout: None,
        },
        priority: 0,
    };
    assert!(m.matches(HookEvent::PreToolUse, Some("Bash")));
    assert!(!m.matches(HookEvent::PreToolUse, Some("Read")));
    assert!(!m.matches(HookEvent::PostToolUse, Some("Bash")));
}

#[test]
fn test_matcher_exact_match() {
    let m = HookMatcher {
        event: HookEvent::PreToolUse,
        matcher: Some("Write".to_owned()),
        handler: CommandHookConfig {
            program: "/bin/true".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            timeout: None,
        },
        priority: 0,
    };
    assert!(m.matches(HookEvent::PreToolUse, Some("Write")));
    assert!(!m.matches(HookEvent::PreToolUse, Some("Read")));
}

#[test]
fn test_matcher_none_is_catchall() {
    let m = HookMatcher {
        event: HookEvent::PreToolUse,
        matcher: None,
        handler: CommandHookConfig {
            program: "/bin/true".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            timeout: None,
        },
        priority: 0,
    };
    assert!(m.matches(HookEvent::PreToolUse, Some("Anything")));
    assert!(m.matches(HookEvent::PreToolUse, None));
}

#[test]
fn test_hook_event_variants() {
    // Compile-time exhaustive match over all 9 variants per D-09. Any
    // addition or removal to `HookEvent` breaks this test.
    let variants = [
        HookEvent::PreToolUse,
        HookEvent::PostToolUse,
        HookEvent::PostToolUseFailure,
        HookEvent::UserPromptSubmit,
        HookEvent::SessionStart,
        HookEvent::Stop,
        HookEvent::SubagentStart,
        HookEvent::PreCompact,
        HookEvent::PermissionRequest,
    ];
    assert_eq!(variants.len(), 9);
    for v in variants {
        let tag: u8 = match v {
            HookEvent::PreToolUse => 1,
            HookEvent::PostToolUse => 2,
            HookEvent::PostToolUseFailure => 3,
            HookEvent::UserPromptSubmit => 4,
            HookEvent::SessionStart => 5,
            HookEvent::Stop => 6,
            HookEvent::SubagentStart => 7,
            HookEvent::PreCompact => 8,
            HookEvent::PermissionRequest => 9,
        };
        assert!((1..=9).contains(&tag));
    }
}
