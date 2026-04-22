//! Criterion micro-bench for the five-layer policy cascade (plan 05-03 /
//! ENG-07 / CONTEXT D-18).
//!
//! Target: p99 < 10 μs for a single `cascade::resolve` call over ~1000 rules
//! (800 deny + 150 allow + 50 ask). Glob patterns compiled once at
//! `Policy::from_config` time and cached as `Arc<glob::Pattern>` so the hot
//! path is allocation-free.
//!
//! Calls `cascade::resolve` directly (the pub sync helper) so Criterion's
//! timing window does not include tokio-runtime overhead from the async
//! `helios_core::traits::Policy::evaluate` wrapper. The bench iterates
//! deterministic deny/allow/ask/fallthrough targets so the measured mean
//! reflects the realistic mix — worst case is the fallthrough path (scans all
//! 1000 rules before defaulting to Allow).
//!
//! Run: `cargo bench -p helios-engine --bench policy_cascade`.
//! Smoke-gate: `cargo bench -p helios-engine --bench policy_cascade -- --test`
//! compiles the bench and executes one iteration per group.

use std::time::Duration;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};

use helios_core::hook::HookOutcome;
use helios_core::id::ToolCallId;
use helios_core::tool::ToolCall;

use helios_engine::Mode; // B1: re-exported from context (NOT policy)
use helios_engine::policy::{Policy, cascade};

/// Build a ~1000-rule policy: 800 deny + 150 allow + 50 ask (RESEARCH §5.3).
/// Rule names are synthetic (`Deny0`..`Deny799` etc.) so matches are
/// predictable by construction.
fn build_1k_policy() -> Policy {
    let deny: Vec<String> = (0..800).map(|i| format!("Deny{i}")).collect();
    let allow: Vec<String> = (0..150).map(|i| format!("Allow{i}")).collect();
    let ask: Vec<String> = (0..50).map(|i| format!("Ask{i}")).collect();
    Policy::from_config(deny, allow, ask, Mode::Default).expect("compile 1k-rule policy fixture")
}

/// 100 synthetic calls — names cover all four cascade exit paths:
/// - 25 deny hits (`Deny0`..`Deny24`)
/// - 25 allow hits (`Allow0`..`Allow24`)
/// - 25 ask hits (`Ask0`..`Ask24`)
/// - 25 fallthrough to default-allow (`Other0`..`Other24`) — worst case,
///   scans all 1000 rules.
fn sample_calls() -> Vec<ToolCall> {
    let mut v = Vec::with_capacity(100);
    for i in 0..25 {
        v.push(make_call(&format!("Deny{i}")));
    }
    for i in 0..25 {
        v.push(make_call(&format!("Allow{i}")));
    }
    for i in 0..25 {
        v.push(make_call(&format!("Ask{i}")));
    }
    for i in 0..25 {
        v.push(make_call(&format!("Other{i}")));
    }
    v
}

fn make_call(name: &str) -> ToolCall {
    ToolCall {
        id: ToolCallId::new(),
        name: name.into(),
        input: serde_json::json!({}),
    }
}

fn cascade_bench(c: &mut Criterion) {
    let policy = build_1k_policy();
    let calls = sample_calls();
    let empty_outcomes: Vec<HookOutcome> = Vec::new();

    let mut g = c.benchmark_group("policy_cascade");
    g.sample_size(200)
        .measurement_time(Duration::from_secs(15))
        .warm_up_time(Duration::from_secs(2));

    // Best-case — first rule matches (Deny0).
    let first_call = make_call("Deny0");
    g.bench_function("resolve_deny_first_rule", |b| {
        b.iter(|| cascade::resolve(&policy, &first_call, &empty_outcomes));
    });

    // Worst case — no rule matches, all 1000 rules scanned.
    let fallthrough_call = make_call("NoMatchAtAll");
    g.bench_function("resolve_fallthrough_1k_scan", |b| {
        b.iter(|| cascade::resolve(&policy, &fallthrough_call, &empty_outcomes));
    });

    // Realistic mixed workload — 100 calls across all four exit paths.
    g.bench_function("resolve_mixed_100_calls", |b| {
        b.iter_batched(
            || calls.clone(),
            |calls| {
                for c in &calls {
                    let _ = cascade::resolve(&policy, c, &empty_outcomes);
                }
            },
            BatchSize::SmallInput,
        );
    });

    g.finish();
}

criterion_group!(benches, cascade_bench);
criterion_main!(benches);
