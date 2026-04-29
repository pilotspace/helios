//! Criterion benchmark scaffolding for the BENCH-03 alpha ship-gate
//! (Phase 9: `p99 <= 200 ms` over a 100-session x 100-episode corpus).
//!
//! **Phase 2 deliverable:** the harness exists, compiles, and produces a
//! measurement when run against a live Lunaris backend. **Phase 9 gate:**
//! `cargo bench` produces p99 numbers that satisfy the 200 ms budget.
//!
//! This Phase 2 plan only verifies the harness compiles and `cargo bench
//! -- --test` exits 0 (criterion's smoke mode — runs each bench function
//! exactly once instead of the full sample group). The actual p99 gate
//! runs at Phase 9 BENCH-03.
//!
//! ## Skip discipline (T-02-04-04 mirror)
//!
//! - `HELIOS_LUNARIS_INTEGRATION != "1"` → skip with eprintln.
//! - Neither `MOON_URL` nor `PG_URL` set → skip with eprintln.
//! - `Lunaris::open` failure → criterion exits non-zero (legitimate failure
//!   — operator opted into integration mode but the backend is unreachable).
//!
//! ## Running locally
//!
//! ```bash
//! # Full bench against live Moon (Phase 9 BENCH-03 gate target):
//! HELIOS_LUNARIS_INTEGRATION=1 MOON_URL=moon://127.0.0.1:6379 \
//!     cargo bench -p helios-memory --bench recall_latency
//!
//! # CI smoke (no backend required; just proves the harness compiles + runs):
//! cargo bench -p helios-memory --bench recall_latency -- --test
//! ```
//!
//! ## Reproducibility
//!
//! The 10 k-episode corpus (100 sessions × 100 episodes) is generated from a
//! single hard-coded seed (`SEED = 0xDEADBEEF`) so every run produces the
//! same content distribution. CONTEXT.md §"Specific Ideas" bullet 4
//! explicitly calls out this seed.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use helios_core::{
    event::AgentEvent,
    id::{ConversationId, PlanNodeId, SessionId},
    memory::RecallQuery,
    traits::{ApprovalPrompt, ApprovalResponse, EventSink, MemoryPort},
};
use helios_memory::{ConsolidatorConfig, LunarisPort, LunarisPortConfig};
use rand::{Rng, SeedableRng};

/// Number of sessions in the corpus. Phase 9 BENCH-03 gates against
/// session-scoped recall, so the corpus must contain enough sessions that
/// the AND-composed session filter (D-02) actually narrows the candidate
/// set on every recall call.
const SESSIONS: usize = 100;
/// Episodes per session. 100 sessions × 100 episodes = 10 k corpus.
const EPISODES_PER_SESSION: usize = 100;
/// Reproducible RNG seed per CONTEXT.md §"Specific Ideas" bullet 4.
const SEED: u64 = 0xDEADBEEF;

/// Minimal no-op `EventSink`. The bench fires a `Recalled` event on every
/// `recall` / `build_context` call; sinking to `()` keeps the measurement
/// focused on the storage hot path, not the event-bus tail.
struct NullSink;

#[async_trait]
impl EventSink for NullSink {
    async fn emit(&self, _ev: AgentEvent) {}
    async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
        ApprovalResponse::Deny
    }
}

/// Pick a reachable backend URL; returns `None` on CI / laptops without
/// `HELIOS_LUNARIS_INTEGRATION=1` and a `MOON_URL` / `PG_URL` env var set.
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

/// Synthesize a lorem-esque content string for the given iteration index.
/// Word count varies in `[20, 40)` so the chunker (lunaris-side) sees
/// non-uniform input — important for the BM25 branch's IDF normalization.
fn synthesize_content<R: Rng>(rng: &mut R, idx: usize) -> String {
    const WORDS: &[&str] = &[
        "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india",
        "juliet", "kilo", "lima", "mike", "november", "oscar", "papa", "quebec", "romeo", "sierra",
        "tango",
    ];
    let wc = 20 + rng.gen_range(0..20);
    let mut out = format!("iter-{idx}: ");
    for _ in 0..wc {
        out.push_str(WORDS[rng.gen_range(0..WORDS.len())]);
        out.push(' ');
    }
    out
}

/// Build the 10 k-episode corpus against a live `LunarisPort`. Returns the
/// session ids so the bench can cycle queries deterministically across them.
async fn build_corpus(port: &LunarisPort) -> Vec<SessionId> {
    let mut rng = rand::rngs::StdRng::seed_from_u64(SEED);
    let mut sids = Vec::with_capacity(SESSIONS);
    for s in 0..SESSIONS {
        let sid = SessionId::new();
        let cid = ConversationId::new_single_session();
        for i in 0..EPISODES_PER_SESSION {
            let content = synthesize_content(&mut rng, s * EPISODES_PER_SESSION + i);
            let ev = AgentEvent::PlanStep {
                node_id: PlanNodeId::new(),
                summary: content,
                parent: None,
            };
            port.project_by_conversation(sid, cid, &ev)
                .await
                .expect("project");
        }
        sids.push(sid);
    }
    sids
}

fn recall_benches(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");
    let Some(url) = probe_backend() else {
        eprintln!(
            "SKIP recall_latency bench: set HELIOS_LUNARIS_INTEGRATION=1 + MOON_URL or PG_URL to run"
        );
        return;
    };

    // One-time setup: open Lunaris, build the 10 k-episode corpus, prewarm
    // both DashMap entries and (when present) the BGE reranker cache.
    let (port, sids) = runtime.block_on(async {
        let lunaris = Arc::new(
            lunaris::Lunaris::open(&url)
                .await
                .expect("open lunaris for bench"),
        );
        let sink: Arc<dyn EventSink> = Arc::new(NullSink);
        let port = LunarisPort::new(
            lunaris,
            LunarisPortConfig {
                reranker: None,
                consolidator: ConsolidatorConfig::AutoEnable,
                audit_recalls: false,
            },
            sink,
        );
        let sids = build_corpus(&port).await;
        // Prewarm: one recall per session warms the per-session DashMap entry
        // (D-05) and primes the reranker cache when present.
        for sid in &sids {
            let _ = port
                .recall(RecallQuery {
                    session_id: *sid,
                    query: String::new(),
                    top_k: 5,
                    filter: None,
                    as_of: None,
                    conversation_id: None,
                })
                .await;
        }
        (port, sids)
    });

    let sids = Arc::new(sids);
    let mut group = c.benchmark_group("recall_latency");
    // Group config mirrors `lunaris-bench/benches/recall_hot_path.rs:74-79`
    // verbatim — same sample / measurement budget makes p99 numbers
    // comparable across the lunaris and helios benches.
    group.sample_size(50);
    group.measurement_time(Duration::from_secs(20));
    group.warm_up_time(Duration::from_secs(3));
    group.throughput(Throughput::Elements(1));

    // `AtomicUsize` round-robin counter — one per bench function — so each
    // iteration picks a different session, defeating trivial caching while
    // staying deterministic across runs (counters are not reset between
    // sample batches; that's intentional).
    let build_counter = Arc::new(AtomicUsize::new(0));
    {
        let port = &port;
        let sids = sids.clone();
        let counter = build_counter.clone();
        group.bench_function("build_context", |b| {
            b.to_async(&runtime).iter(|| {
                let sids = sids.clone();
                let counter = counter.clone();
                async move {
                    let i = counter.fetch_add(1, Ordering::Relaxed);
                    let sid = sids[i % sids.len()];
                    let cid = ConversationId::new_single_session();
                    let _ = port
                        .build_context_by_conversation(sid, cid, 4096)
                        .await
                        .expect("build_context");
                }
            });
        });
    }

    let recall_counter = Arc::new(AtomicUsize::new(0));
    {
        let port = &port;
        let sids = sids.clone();
        let counter = recall_counter.clone();
        group.bench_function("recall_session_scoped", |b| {
            b.to_async(&runtime).iter(|| {
                let sids = sids.clone();
                let counter = counter.clone();
                async move {
                    let i = counter.fetch_add(1, Ordering::Relaxed);
                    let sid = sids[i % sids.len()];
                    let _ = port
                        .recall(RecallQuery {
                            session_id: sid,
                            query: "brown fox".into(),
                            top_k: 5,
                            filter: None,
                            as_of: None,
                            conversation_id: None,
                        })
                        .await
                        .expect("recall");
                }
            });
        });
    }

    group.finish();
}

criterion_group!(benches, recall_benches);
criterion_main!(benches);
