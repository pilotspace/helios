//! Criterion benchmark for the hybrid RRF recall path — Phase 17b T8 perf gate.
//!
//! # Gate
//!
//! Per Phase 17b requirements, p99 recall latency must be ≤ 200 ms for a
//! session-scoped query over a 10 k-episode corpus.  **This bench validates
//! only the `InMemoryPort` (dev-only fallback) path**, which has no BM25 / RRF
//! / vector ANN overhead.  The in-memory path should be orders of magnitude
//! below the gate; if it is not, the O(N) scan or post-filter has regressed.
//!
//! The authoritative Lunaris/RRF gate is `benches/recall_latency.rs`
//! (BENCH-03).  This bench is a **sanity scaffold** that proves the recipe
//! post-filter does not dominate and compiles against the dev feature.
//!
//! # Skip discipline
//!
//! - Requires `--features dev-no-lunaris` to compile (gated at the module
//!   level via `#![cfg(feature = "dev-no-lunaris")]`).
//! - No live backend needed — uses `InMemoryPort` exclusively.
//!
//! # Running locally
//!
//! ```bash
//! # Sanity run (fast, no statistical sampling):
//! cargo bench -p helios-memory --bench recall_perf \
//!     --features dev-no-lunaris -- --warm-up-time 1 --measurement-time 3
//!
//! # Full criterion run:
//! cargo bench -p helios-memory --bench recall_perf --features dev-no-lunaris
//! ```
//!
//! # p99 note
//!
//! Criterion's `BenchmarkGroup::sample_size` controls the number of outer
//! samples (default 100).  p99 is the 99th-percentile of per-iteration
//! measurements Criterion collects.  We configure `sample_size(100)` so the
//! p99 bucket is statistically meaningful.  The criterion HTML report shows
//! the full distribution.  The 200 ms gate is documented here; Criterion
//! does not assert it — the `test_perf_10k_episodes_p99_recall_200ms`
//! unit test in `episodic_log.rs` (run with `--ignored --release`) does.
//!
//! # Corpus
//!
//! 10 000 episodes seeded into a single `ConversationId` (matching the
//! BENCH-03 corpus shape).  Content varies over 20 NATO-alphabet words so the
//! keyword filter has non-trivial work to do even in the stub path.
#![cfg(feature = "dev-no-lunaris")]

use std::sync::Arc;
use std::time::Duration;

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use helios_core::{
    event::AgentEvent,
    id::{ConversationId, SessionId},
    traits::MemoryPort,
};
use helios_memory::{InMemoryPort, recipes::episodic_log::EpisodicLog};

/// Number of synthetic episodes to seed per bench corpus.
const CORPUS_SIZE: usize = 10_000;

/// NATO-alphabet word pool used for content variation.
const WORDS: &[&str] = &[
    "alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india", "juliet",
    "kilo", "lima", "mike", "november", "oscar", "papa", "quebec", "romeo", "sierra", "tango",
];

/// Deterministic content for episode `idx` — varies word selection so the
/// post-filter sees realistic content diversity.
fn episode_content(idx: usize) -> String {
    let mut parts = Vec::with_capacity(6);
    // Deterministic word selection without pulling rand into benches.
    for offset in 0..5 {
        parts.push(WORDS[(idx + offset) % WORDS.len()]);
    }
    // Embed a phase tag so the recipe post-filter exercises the metadata path.
    let phase = if idx % 2 == 0 { "plan" } else { "act" };
    let words = parts.join(" ");
    format!(
        r#"{{"helios.recipe":"episodic_log","helios.phase":"{phase}","helios.citations":[],"helios.episode_id":"ep_bench_{idx}","content":"episode {idx}: {words}"}}"#
    )
}

/// Build a 10 k-episode corpus into `port` for `conversation_id`.
///
/// Uses `project_by_conversation` (the write path exercised in production) so
/// the bench is realistic.  The runtime overhead of seeding is excluded from
/// the measurement by running this in `iter_setup`.
async fn seed_corpus(port: &InMemoryPort, session_id: SessionId, conversation_id: ConversationId) {
    for i in 0..CORPUS_SIZE {
        let event = AgentEvent::UserPrompt {
            text: episode_content(i),
        };
        port.project_by_conversation(session_id, conversation_id, &event)
            .await
            .expect("seed project_by_conversation");
    }
}

fn recall_perf_benches(c: &mut Criterion) {
    let runtime = tokio::runtime::Runtime::new().expect("tokio runtime");

    // ── One-time corpus setup outside the timing loop ─────────────────────
    let (port_arc, session_id, conversation_id) = runtime.block_on(async {
        let port = Arc::new(InMemoryPort::new());
        let sid = SessionId::new();
        let cid = ConversationId::new();
        seed_corpus(&*port, sid, cid).await;
        (port, sid, cid)
    });

    let log = EpisodicLog::new(
        port_arc.clone() as Arc<dyn MemoryPort>,
        session_id,
        conversation_id,
    );

    let mut group = c.benchmark_group("recall_perf");
    group.sample_size(100);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(3));
    // Each iteration is one recall call over the 10 k corpus.
    group.throughput(Throughput::Elements(1));

    group.bench_function("episodic_log_recall_10k", |b| {
        b.to_async(&runtime).iter(|| {
            let log = log.clone();
            async move {
                let result = log.recall("episode", 20).await.expect("recall");
                // Prevent the optimizer from eliding the recall entirely.
                std::hint::black_box(result);
            }
        });
    });

    group.finish();
}

criterion_group!(benches, recall_perf_benches);
criterion_main!(benches);
