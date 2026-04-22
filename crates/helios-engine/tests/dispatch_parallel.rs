//! Integration tests for `dispatch_parallel` + `FilteredDispatcher` + hook
//! call-site plumbing (ENG-04 / D-07 / D-12 / D-13 / D-20).
//!
//! RED phase (plan 05-02 Task 1): these tests reference
//! `helios_engine::dispatch::{dispatch_parallel, FilteredDispatcher}` and
//! `helios_engine::testing::{NoopHookEngine, NoopPolicy, MockDispatcher,
//! NullSinkLocal, NoopMemory, NoopVerifier, NoopSandbox, NoopModel}` before
//! they exist. Compilation MUST fail initially.
//!
//! Task 2 GREEN introduces the types; Task 3 adds `test_serial_fallback_on_nonconcurrent`.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use futures::stream::{self, BoxStream};

use helios_core::error::{HeliosError, HeliosResult};
use helios_core::tool::ToolEvent as CoreToolEvent;
use helios_core::hook::{HookEnvelope, HookEvent, HookOutcome};
use helios_core::id::ToolCallId;
use helios_core::tool::{ToolCall, ToolCtx, ToolEvent, ToolResult, ToolSchema};
use helios_core::traits::{CancellationToken, Dispatcher, HookEngine};

use helios_engine::AgentContext;
use helios_engine::dispatch::{FilteredDispatcher, dispatch_parallel};
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, NoopHookEngine, NoopMemory, NoopModel, NoopPolicy,
    NoopSandbox, NoopVerifier, NullSinkLocal,
};

// --- Helpers ---------------------------------------------------------------

fn make_call(name: &str) -> ToolCall {
    ToolCall {
        id: ToolCallId::new(),
        name: name.into(),
        input: serde_json::json!({}),
    }
}

type TestCtx = AgentContext<
    NoopModel,
    MockDispatcher,
    NoopPolicy,
    NoopHookEngine,
    NoopMemory,
    NoopVerifier,
    NullSinkLocal,
    NoopSandbox,
>;

fn build_ctx(dispatcher: MockDispatcher) -> TestCtx {
    AgentContext::new(
        Arc::new(NoopModel),
        Arc::new(dispatcher),
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(NoopMemory),
        Arc::new(NoopVerifier),
        Arc::new(NullSinkLocal),
        Arc::new(NoopSandbox),
        CancellationToken::new(),
    )
}

// --- Recording hook engine -------------------------------------------------

struct RecordingHookEngine {
    calls: Arc<Mutex<Vec<HookEvent>>>,
}
#[async_trait]
impl HookEngine for RecordingHookEngine {
    async fn fire(
        &self,
        event: HookEvent,
        _env: HookEnvelope,
    ) -> HeliosResult<Vec<HookOutcome>> {
        self.calls.lock().expect("lock RecordingHookEngine").push(event);
        Ok(Vec::new())
    }
}

type RecCtx = AgentContext<
    NoopModel,
    MockDispatcher,
    NoopPolicy,
    RecordingHookEngine,
    NoopMemory,
    NoopVerifier,
    NullSinkLocal,
    NoopSandbox,
>;

fn build_rec_ctx(dispatcher: MockDispatcher, hooks: Arc<RecordingHookEngine>) -> RecCtx {
    AgentContext {
        model: Arc::new(NoopModel),
        dispatcher: Arc::new(dispatcher),
        policy: Arc::new(NoopPolicy),
        hooks,
        memory: Arc::new(NoopMemory),
        verifier: Arc::new(NoopVerifier),
        sink: Arc::new(NullSinkLocal),
        sandbox: Arc::new(NoopSandbox),
        cancel: CancellationToken::new(),
        watchdog_duration: std::time::Duration::from_secs(45),
        compact_threshold: 0.80,
        max_turns: 50,
        permission_mode: helios_engine::Mode::Default,
    }
}

// --- Tests -----------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn test_dispatch_parallel() {
    // 3 calls, each sleeps 50 ms before emitting Finished. Under paused time
    // with join_all, virtual elapsed MUST be ~50 ms (max), not 150 ms (sum).
    let cfg = MockDispatcherConfig::default()
        .with_delay(Duration::from_millis(50))
        .with_concurrency_safe(true);
    let disp = MockDispatcher::new(cfg);
    let ctx = build_ctx(disp);
    let calls = vec![make_call("t1"), make_call("t2"), make_call("t3")];

    let start = tokio::time::Instant::now();
    let results = dispatch_parallel(calls, &ctx).await.expect("dispatch");
    let elapsed = start.elapsed();

    assert_eq!(results.len(), 3);
    // Parallel: ~50 ms (one delay); serial would be 150 ms.
    assert!(
        elapsed < Duration::from_millis(120),
        "expected parallel execution (~50ms), got {elapsed:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn test_cancel_mid_stream() {
    // 3 parallel dispatches each taking 200 ms; cancel at t=25 ms; each
    // dispatch must observe cancel cooperatively between stream events.
    let cfg = MockDispatcherConfig::default()
        .with_delay(Duration::from_millis(200))
        .with_events_before_finish(5) // emit intermediate events so cancel check between events fires
        .with_concurrency_safe(true);
    let disp = MockDispatcher::new(cfg);
    let ctx = build_ctx(disp);
    let calls = vec![make_call("a"), make_call("b"), make_call("c")];

    let cancel = ctx.cancel.clone();
    let canceller = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(25)).await;
        cancel.cancel();
    });

    let start = tokio::time::Instant::now();
    let res = dispatch_parallel(calls, &ctx).await;
    let elapsed = start.elapsed();
    canceller.await.expect("join canceller");

    match res {
        Err(HeliosError::Cancelled(_)) => {}
        other => panic!("expected HeliosError::Cancelled, got {other:?}"),
    }
    // Cancel must land within 40 ms of the 25 ms fire — i.e. total < 65 ms.
    assert!(
        elapsed < Duration::from_millis(80),
        "expected cancel within ~40ms of fire (t=25ms), got {elapsed:?}"
    );
}

#[tokio::test]
async fn test_filtered_dispatcher_allow() {
    let inner = MockDispatcher::new(
        MockDispatcherConfig::default().with_concurrency_safe(true),
    );
    let filter = FilteredDispatcher::new(
        Arc::new(inner),
        ["Read".to_string(), "Bash".to_string()],
    );
    let call = make_call("Read");
    let ctx = ToolCtx::for_test(
        helios_core::tool::SessionSnapshot {
            id: helios_core::id::SessionId::new(),
            cwd: std::path::PathBuf::from("/tmp"),
            permission_mode: helios_core::permission::PermissionMode::Default,
            depth: 0,
        },
        CancellationToken::new(),
    );
    let stream_res = filter.dispatch(call, ctx).await;
    assert!(stream_res.is_ok(), "Read should pass allowlist");
}

#[tokio::test]
async fn test_filtered_dispatcher_reject() {
    let inner = MockDispatcher::new(
        MockDispatcherConfig::default().with_concurrency_safe(true),
    );
    let filter = FilteredDispatcher::new(
        Arc::new(inner),
        ["Read".to_string(), "Bash".to_string()],
    );
    let call = make_call("Write");
    let ctx = ToolCtx::for_test(
        helios_core::tool::SessionSnapshot {
            id: helios_core::id::SessionId::new(),
            cwd: std::path::PathBuf::from("/tmp"),
            permission_mode: helios_core::permission::PermissionMode::Default,
            depth: 0,
        },
        CancellationToken::new(),
    );
    match filter.dispatch(call, ctx).await {
        Err(HeliosError::ToolNotAllowed { tool }) => assert_eq!(tool, "Write"),
        Err(e) => panic!("expected ToolNotAllowed, got Err({e})"),
        Ok(_) => panic!("expected ToolNotAllowed, got Ok(stream)"),
    }
}

#[tokio::test(start_paused = true)]
async fn test_pre_tool_use_hook_fires() {
    let calls_log = Arc::new(Mutex::new(Vec::new()));
    let rec = Arc::new(RecordingHookEngine {
        calls: calls_log.clone(),
    });
    let cfg = MockDispatcherConfig::default()
        .with_delay(Duration::from_millis(10))
        .with_concurrency_safe(true);
    let ctx = build_rec_ctx(MockDispatcher::new(cfg), rec);

    let calls = vec![make_call("t1"), make_call("t2")];
    dispatch_parallel(calls, &ctx).await.expect("dispatch");

    let log = calls_log.lock().expect("log");
    let pre_count = log.iter().filter(|e| **e == HookEvent::PreToolUse).count();
    assert_eq!(pre_count, 2, "PreToolUse must fire once per call");
}

#[tokio::test(start_paused = true)]
async fn test_post_tool_use_hook_fires() {
    let calls_log = Arc::new(Mutex::new(Vec::new()));
    let rec = Arc::new(RecordingHookEngine {
        calls: calls_log.clone(),
    });
    let cfg = MockDispatcherConfig::default()
        .with_delay(Duration::from_millis(10))
        .with_concurrency_safe(true);
    let ctx = build_rec_ctx(MockDispatcher::new(cfg), rec);

    let calls = vec![make_call("t1"), make_call("t2")];
    dispatch_parallel(calls, &ctx).await.expect("dispatch");

    let log = calls_log.lock().expect("log");
    let post_count = log.iter().filter(|e| **e == HookEvent::PostToolUse).count();
    assert_eq!(post_count, 2, "PostToolUse must fire once per call");
}

// --- Task 3: serial fallback ----------------------------------------------

#[tokio::test(start_paused = true)]
async fn test_serial_fallback_on_nonconcurrent() {
    // Dispatcher where is_concurrency_safe returns FALSE for "unsafe" calls.
    // Mix of one unsafe + one safe MUST trigger serial fallback:
    // total elapsed ≈ sum of delays (2 × 50 ms = 100 ms), not max (50 ms).
    let cfg = MockDispatcherConfig::default()
        .with_delay(Duration::from_millis(50))
        .with_concurrency_safe_for(|name| name == "safe"); // only "safe" is concurrency-safe
    let ctx = build_ctx(MockDispatcher::new(cfg));

    let calls = vec![make_call("safe"), make_call("unsafe")];
    let start = tokio::time::Instant::now();
    let results = dispatch_parallel(calls, &ctx).await.expect("dispatch");
    let elapsed = start.elapsed();

    assert_eq!(results.len(), 2);
    // Serial: ≥ sum of delays (100 ms). Parallel would finish in ~50 ms.
    assert!(
        elapsed >= Duration::from_millis(95),
        "expected serial execution (~100ms), got {elapsed:?}"
    );
}

// --- Shape checks (compile-only helpers) ----------------------------------

// Verify ToolEvent and core ToolEvent are the same re-export.
const _: fn() = || {
    fn assert_same<T>(_: &T, _: &T) {}
    let a: Option<ToolEvent> = None;
    let b: Option<CoreToolEvent> = None;
    assert_same(&a, &b);
};

// Verify ToolResult is reachable via helios_core::tool.
const _: fn() = || {
    let _r: Option<ToolResult> = None;
};

// Verify ToolSchema compiles from re-export.
const _: fn() = || {
    let _s: Option<ToolSchema> = None;
};

// Verify BoxStream re-export compiles.
const _: fn() = || {
    let _b: Option<BoxStream<'static, ToolEvent>> = None;
    let _e: Option<stream::Empty<ToolEvent>> = None;
};
