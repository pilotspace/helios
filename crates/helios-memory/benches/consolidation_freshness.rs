//! Criterion bench for the BENCH-04 **consolidation freshness** ship gate
//! (CONTEXT D-09: Episode ingest → consolidated fact in recall ≤ 60 s).
//!
//! Measures the wall-clock delay from `project(sid, episode)` →
//! `compact(sid)` → polling `recall(sid, query)` until the consolidated
//! fact surfaces. This is the end-to-end freshness SLO the scorecard
//! gates on (`PerfGateResults::consolidation_freshness_s`).
//!
//! ## Skip discipline (mirrors `recall_latency.rs`)
//!
//! - `HELIOS_LUNARIS_INTEGRATION != "1"` → skip with `eprintln!` and
//!   return before `c.bench_function` is called. Keeps CI laptops (no
//!   Lunaris backend) from failing the workspace bench build.
//! - Neither `MOON_URL` nor `PG_URL` set → skip.
//!
//! ## Running locally
//!
//! ```bash
//! HELIOS_LUNARIS_INTEGRATION=1 MOON_URL=moon://127.0.0.1:6379 \
//!     cargo bench -p helios-memory --bench consolidation_freshness
//! ```
//!
//! ## Timing budget
//!
//! The D-11 threshold is 60 s, so `measurement_time(120 s)` gives the
//! sampler ≥ 2× headroom, and `sample_size(10)` keeps total wall clock
//! finite (~10 × 60 s worst case + setup).

use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use criterion::{Criterion, criterion_group, criterion_main};
use helios_core::{
    event::AgentEvent,
    id::{ConversationId, PlanNodeId, SessionId},
    memory::RecallQuery,
    traits::{ApprovalPrompt, ApprovalResponse, EventSink, MemoryPort},
};
use helios_memory::{ConsolidatorConfig, LunarisPort, LunarisPortConfig};
use uuid::Uuid;

/// Null `EventSink` — the bench emits `Recalled` events on every recall
/// call; piping them to a no-op keeps the measurement focused on the
/// ingest → compact → recall hot path.
struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

/// Resolve a backend URL — mirrors `recall_latency.rs::probe_backend`.
/// Returns `None` when integration mode is off so the bench can skip
/// cleanly on CI.
fn probe_backend() -> Option<String> {
    if std::env::var("HELIOS_LUNARIS_INTEGRATION").ok().as_deref() != Some("1") {
        return None;
    }
    for env in ["MOON_URL", "PG_URL"] {
        if let Ok(url) = std::env::var(env)
            && !url.is_empty()
        {
            return Some(url);
        }
    }
    None
}

/// Wait up to `deadline` for `marker` to appear in `recall(sid, marker)`.
/// Returns the elapsed time on success, or `deadline` if the fact never
/// surfaced (bench iteration records the upper bound — aggregator
/// flags it as gate failure because elapsed ≥ 60 s threshold).
async fn wait_for_fact(
    port: &LunarisPort,
    sid: SessionId,
    marker: &str,
    deadline: Duration,
) -> Duration {
    let start = Instant::now();
    loop {
        let elapsed = start.elapsed();
        if elapsed >= deadline {
            return elapsed;
        }
        let hits = port
            .recall(RecallQuery {
                session_id: sid,
                query: marker.to_string(),
                top_k: 1,
                filter: None,
                as_of: None,
                conversation_id: None,
            })
            .await
            .unwrap_or_default();
        if hits.iter().any(|ep| ep.content.contains(marker)) {
            return start.elapsed();
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
}

fn consolidation_freshness_bench(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let Some(url) = probe_backend() else {
        eprintln!(
            "SKIP consolidation_freshness bench: set HELIOS_LUNARIS_INTEGRATION=1 + MOON_URL or PG_URL to run"
        );
        return;
    };

    // One-time setup: open Lunaris, build a single LunarisPort. The bench
    // allocates a fresh SessionId per iter so consolidation runs are
    // independent (D-05 per-session DashMap scoping).
    let port = runtime.block_on(async {
        let lunaris = Arc::new(
            lunaris::Lunaris::open(&url)
                .await
                .expect("open lunaris for bench"),
        );
        let sink: Arc<dyn EventSink> = Arc::new(NullSink);
        Arc::new(LunarisPort::new(
            lunaris,
            LunarisPortConfig {
                reranker: None,
                consolidator: ConsolidatorConfig::AutoEnable,
                audit_recalls: false,
            },
            sink,
        ))
    });

    let mut group = c.benchmark_group("consolidation_freshness");
    group.sample_size(10);
    group.measurement_time(Duration::from_secs(120));
    group.warm_up_time(Duration::from_secs(1));

    {
        let port = port.clone();
        let rt_handle = runtime.handle().clone();
        group.bench_function("compact-to-recall", move |b| {
            let port = port.clone();
            let rt_handle = rt_handle.clone();
            b.iter_custom(move |iters| {
                let port = port.clone();
                let rt_handle = rt_handle.clone();
                rt_handle.block_on(async move {
                    let mut total = Duration::ZERO;
                    for _ in 0..iters {
                        let sid = SessionId::new();
                        let marker = format!("helios-bench-{}", Uuid::new_v4());
                        let ev = AgentEvent::PlanStep {
                            node_id: PlanNodeId::new(),
                            summary: marker.clone(),
                            parent: None,
                        };
                        let cid = ConversationId::new_single_session();
                        port.project_by_conversation(sid, cid, &ev)
                            .await
                            .expect("project");
                        let _ = port.compact_by_conversation(cid).await.expect("compact");
                        let elapsed =
                            wait_for_fact(&port, sid, &marker, Duration::from_secs(60)).await;
                        total += elapsed;
                    }
                    total
                })
            });
        });
    }

    group.finish();
}

criterion_group!(benches, consolidation_freshness_bench);
criterion_main!(benches);
