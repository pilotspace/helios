//! Criterion bench harness for the agent-loop overhead ship gate
//! (CONTEXT D-26: p50 ≤ 15 ms, p99 ≤ 40 ms per tool dispatch).
//!
//! Measures one full Plan → Act → Verify → Reflect → Finish turn through
//! `helios_engine::run` with every dep backed by zero-latency mocks. The
//! model emits one `ToolUse` block + `EndTurn`, so a single iteration
//! exercises: consume_stream_with_watchdog → dispatch_parallel →
//! verify_phase → reflect.finish.
//!
//! The plan sketch (RESEARCH §3.6) originally measured an empty `end_turn_immediately`
//! harness, which does NOT invoke dispatch — deviating here (Rule 2: D-26
//! names "per tool dispatch") so the reported numbers actually bound what
//! the ship gate claims to bound.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use tokio_util::sync::CancellationToken;

use helios_core::event::{ContentBlockStart, StreamEvent};
use helios_core::id::{SessionId, ToolCallId};
use helios_core::model::{ModelSpec, Provider, StopReason};
use helios_core::session::Session;
use helios_engine::testing::{
    MockDispatcher, MockDispatcherConfig, MockModel, MockSandbox, MockVerifier, NoopHookEngine,
    NoopMemory, NoopPolicy, NullSinkLocal,
};
use helios_engine::{AgentContext, run};

type BenchCtx = AgentContext<
    MockModel,
    MockDispatcher,
    NoopPolicy,
    NoopHookEngine,
    NoopMemory,
    MockVerifier,
    NullSinkLocal,
    MockSandbox,
>;

fn model_spec() -> ModelSpec {
    ModelSpec::Single {
        provider: Provider::Mock,
        name: "mock".into(),
        version: None,
    }
}

fn build_harness() -> BenchCtx {
    // Script: one tool_use block + EndTurn — exercises dispatch + verify +
    // reflect.finish in a single turn.
    let model = Arc::new(MockModel::from_script(|| {
        let tool_use_id = ToolCallId::new();
        vec![
            StreamEvent::ContentBlockStart {
                index: 0,
                block: ContentBlockStart::ToolUse {
                    id: tool_use_id,
                    name: "Bench".into(),
                },
            },
            StreamEvent::ToolUseStart {
                index: 0,
                tool_use_id,
                name: "Bench".into(),
            },
            StreamEvent::InputJsonDelta {
                index: 0,
                json: "{}".into(),
            },
            StreamEvent::ContentBlockStop { index: 0 },
            StreamEvent::MessageDelta {
                stop_reason: Some(StopReason::EndTurn),
                usage: None,
            },
            StreamEvent::MessageStop,
        ]
    }));
    let dispatcher = Arc::new(MockDispatcher::new(
        MockDispatcherConfig::default().with_concurrency_safe(true),
    ));
    AgentContext::new(
        model,
        dispatcher,
        Arc::new(NoopPolicy),
        Arc::new(NoopHookEngine),
        Arc::new(NoopMemory),
        Arc::new(MockVerifier::always_pass()),
        Arc::new(NullSinkLocal),
        Arc::new(MockSandbox::noop()),
        CancellationToken::new(),
    )
}

fn loop_overhead_bench(c: &mut Criterion) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build tokio runtime");

    let mut group = c.benchmark_group("loop_overhead");
    group
        .sample_size(200)
        .measurement_time(Duration::from_secs(20))
        .warm_up_time(Duration::from_secs(3));

    group.bench_function("one_turn_mock_dispatch", |b| {
        b.to_async(&rt).iter_batched(
            build_harness,
            |ctx| async move {
                let sess = Session::new_solo(SessionId::new(), model_spec(), PathBuf::from("/tmp"));
                let _ = run(sess, "bench".into(), &ctx).await.expect("bench run ok");
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

criterion_group!(benches, loop_overhead_bench);
criterion_main!(benches);
