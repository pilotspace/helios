//! Criterion bench harness for the agent-loop overhead ship gate (D-26).
//!
//! # 05-06a (RED) state
//!
//! `helios_engine::run` does not yet exist — the real bench body cannot
//! monomorphize. This file therefore compiles to a *placeholder* group
//! that measures a no-op iterator so the bench target wires up end-to-end
//! (cargo targets, criterion harness, `[[bench]]` entry) without blocking
//! the RED landing.
//!
//! # 05-06b (GREEN) state
//!
//! Replace `placeholder_bench` with the real `one_turn_mock_dispatch` group
//! from RESEARCH §3.6 that builds `AgentContext<MockModel, ..., NullSinkLocal,
//! MockSandbox>` and runs `engine::run(Session::new(...), "bench".into(),
//! &ctx)` per iter, asserting p50 ≤ 15 ms / p99 ≤ 40 ms.

use criterion::{criterion_group, criterion_main, Criterion};

fn placeholder_bench(c: &mut Criterion) {
    c.bench_function("loop_overhead_placeholder", |b| b.iter(|| 0_u32));
}

criterion_group!(benches, placeholder_bench);
criterion_main!(benches);
