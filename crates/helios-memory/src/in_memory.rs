//! **MEM-05 dev-only fallback.** Do not use in production.
//!
//! Gated behind the off-by-default `dev-no-lunaris` feature. The top-level
//! [`compile_error!`] in `crate::lib` (Plan 02-01) fires if this feature is
//! active in a release build.
//!
//! Per `02-CONTEXT.md` D-06 — **minimum-to-pass fidelity**:
//! `HashMap<EpisodeId, Episode>` + session-scope index; **NO BM25, NO RRF,
//! NO rerank**; `compact` is a no-op; `as_of` is a linear filter +
//! HLC-descending sort. A developer running `cargo run --features
//! dev-no-lunaris` sees a yellow banner (CLI side, Phase 8) and a WARN log
//! (this file).
//!
//! # Storage choice — `HashMap`, not `BTreeMap`
//!
//! The `02-CONTEXT.md` D-06 sketch and `02-PATTERNS.md` skeleton both
//! gestured at `BTreeMap<EpisodeId, …>`, but the `id_type!` macro in
//! `helios-core/src/id.rs` derives only `PartialEq + Eq + Hash` for
//! [`EpisodeId`] / [`SessionId`] (not `Ord` / `PartialOrd`). `BTreeMap`
//! requires `K: Ord` and refuses to compile. `HashMap` is the right
//! collection here regardless: every read path re-sorts hits by HLC, so
//! the by-key ordering was never load-bearing — the `BTreeMap` choice was
//! aspirational, not semantic. Documented as a Plan 02-03 deviation
//! (Rule 3 — blocking).
//!
//! Per D-02 (advisor correction) — **session-scope invariant applies here
//! too**: `recall(query)` only returns episodes whose `source` contains
//! `/<query.session_id>/`, regardless of caller filter content.
//!
//! # Locking discipline
//!
//! All locks are `std::sync::Mutex`, NOT `tokio::sync::Mutex`. The
//! workspace-level `#![deny(clippy::await_holding_lock)]` (inherited from
//! `lib.rs`) makes any `.await` inside a guard scope a compile error —
//! `std::sync::Mutex` makes the scope explicit at the syntactic level.
//! Every method below scope-drops its guard before any `.await`.
//!
//! # Poison handling
//!
//! Per CLAUDE.md §Code standards (no `.unwrap()` / `.expect()` in library
//! code), every `Mutex::lock()` site maps `PoisonError` to
//! [`HeliosError::Memory`] via [`MemoryError`] and propagates with `?`.
//! Tests inside `#[cfg(test)] mod tests` may use `.expect("reason")` per
//! CLAUDE.md's explicit test carve-out.

#![cfg(feature = "dev-no-lunaris")]

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    event::AgentEvent,
    id::{EpisodeId, HlcStamp, SessionId},
    memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode},
    traits::MemoryPort,
};

use crate::budget::fit_under_budget;

/// Dev-only in-memory [`MemoryPort`].
///
/// Not wire-compatible with Lunaris. Not performant. Intended purely to
/// unblock `cargo run --features dev-no-lunaris` on a dev box without a
/// live Lunaris daemon and to keep `cargo test` chains fast where the
/// system under test does not need live memory.
///
/// # Invariants
///
/// 1. `episodes` is keyed by `EpisodeId`; `by_session` maps each
///    `SessionId` to the insertion-ordered list of `EpisodeId`s belonging
///    to it.
/// 2. `lsn` is a monotonic counter — `project` returns strictly
///    increasing [`Lsn`] values across concurrent calls.
/// 3. D-02 session-scope: every read path (`recall`, `build_context`,
///    `as_of`) re-checks `source.contains("/<sid>/")` even though the
///    `by_session` index already pre-filters; this is defense in depth so
///    a hand-injected episode with the wrong `source` cannot leak across
///    sessions.
/// 4. D-06 minimum-to-pass: no scoring, no RRF, no rerank — `score: 0.0`,
///    `rerank_applied: false` in every returned [`RetrievedEpisode`].
#[derive(Debug, Default)]
pub struct InMemoryPort {
    /// Primary store — episodes keyed by `EpisodeId`.
    episodes: Mutex<HashMap<EpisodeId, Episode>>,
    /// Session-scope index — `EpisodeId`s per session in insert order.
    by_session: Mutex<HashMap<SessionId, Vec<EpisodeId>>>,
    /// Monotonic Lsn counter — increments on each `project` call.
    lsn: AtomicU64,
}

impl InMemoryPort {
    /// Construct a fresh dev-only port.
    ///
    /// Emits a `tracing::warn!` with target `"helios-memory"` on every
    /// invocation per MEM-05 — the yellow CLI banner (Phase 8 helios-cli)
    /// looks for this WARN. Do NOT silence this log.
    #[must_use]
    pub fn new() -> Self {
        tracing::warn!(
            target: "helios-memory",
            "InMemoryPort in use — degraded dev mode; plug in real Lunaris for retrieval quality (MEM-05)"
        );
        Self {
            episodes: Mutex::new(HashMap::new()),
            by_session: Mutex::new(HashMap::new()),
            lsn: AtomicU64::new(1),
        }
    }

    /// Check whether `source` is session-scoped for `sid` per D-02.
    ///
    /// Semantically equivalent to `LunarisPort`'s `source LIKE
    /// 'helios:%/<sid>/%'` filter but cheaper (substring match on the
    /// already-materialized `String`).
    fn session_scope_match(source: &str, sid: &SessionId) -> bool {
        // Episode sources are all `helios:<kind>/<sid>/<tail>` shape per
        // D-01. Check for the canonical `/<sid>/` substring after the
        // `helios:` prefix.
        let needle = format!("/{sid}/");
        source.starts_with("helios:") && source.contains(&needle)
    }

    /// Lock the episodes map, mapping poison to a typed [`HeliosError`].
    fn lock_episodes(
        &self,
    ) -> HeliosResult<std::sync::MutexGuard<'_, HashMap<EpisodeId, Episode>>> {
        self.episodes.lock().map_err(|e| {
            HeliosError::Memory(MemoryError(format!("mutex poisoned (episodes): {e}")))
        })
    }

    /// Lock the by-session index, mapping poison to a typed [`HeliosError`].
    fn lock_by_session(
        &self,
    ) -> HeliosResult<std::sync::MutexGuard<'_, HashMap<SessionId, Vec<EpisodeId>>>> {
        self.by_session.lock().map_err(|e| {
            HeliosError::Memory(MemoryError(format!("mutex poisoned (by_session): {e}")))
        })
    }
}

#[async_trait]
impl MemoryPort for InMemoryPort {
    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn> {
        // Derive a source string of D-01 shape (`helios:<kind>/<sid>/<id>`).
        // The dev port collapses every event onto the `transcript` prefix —
        // fine-grained per-variant prefix routing belongs to LunarisPort
        // (Plan 02-02); this fallback only needs the substring match in
        // `session_scope_match` to catch.
        let id = EpisodeId::new();
        let source_str = format!("helios:transcript/{session_id}/{id}");
        let content = serde_json::to_string(event)
            .map_err(|e| HeliosError::Memory(MemoryError(format!("serialize event: {e}"))))?;
        // Wall-clock millis truncated into u64 (i64 → u64 via .max(0)) so a
        // pre-1970 system clock cannot wrap negatively.
        #[allow(clippy::cast_sign_loss)]
        let wall_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
        // Counter overflow at 2^32 is acceptable in dev fallback (would take
        // ~4 billion projects in a single process); the AtomicU64 cast is
        // intentional (counter field is u32).
        #[allow(clippy::cast_possible_truncation)]
        let counter = self.lsn.fetch_add(1, Ordering::SeqCst) as u32;
        let episode = Episode {
            id,
            source: source_str,
            content,
            t_ref: None,
            hlc: HlcStamp::from_parts(wall_ms, counter, 0),
            metadata: serde_json::Map::new(),
        };
        // Scope-bound lock blocks — NO `.await` while holding either guard.
        {
            let mut eps = self.lock_episodes()?;
            eps.insert(id, episode);
        }
        {
            let mut bs = self.lock_by_session()?;
            bs.entry(session_id).or_default().push(id);
        }
        Ok(Lsn { wall_ms, counter })
    }

    async fn build_context(
        &self,
        session_id: SessionId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        // Gather session-scoped episodes under the lock; release before any
        // await. (No await happens after this block today, but the pattern
        // makes the lint discipline visible to a future maintainer.)
        let mut session_episodes: Vec<Episode> = {
            let eps = self.lock_episodes()?;
            let bs = self.lock_by_session()?;
            let ids = bs.get(&session_id).cloned().unwrap_or_default();
            ids.into_iter()
                .filter_map(|id| eps.get(&id).cloned())
                .filter(|e| Self::session_scope_match(&e.source, &session_id))
                .collect()
        };
        // HLC-descending order — newest first.
        session_episodes.sort_by(|a, b| b.hlc.cmp(&a.hlc));
        let retrieved: Vec<RetrievedEpisode> = session_episodes
            .into_iter()
            .map(|ep| RetrievedEpisode {
                episode: ep,
                score: 0.0,            // D-06 — no scoring in dev fallback
                rerank_applied: false, // D-06 — no rerank in dev fallback
            })
            .collect();
        Ok(fit_under_budget(retrieved, budget_tokens, |re| {
            re.episode.content.as_str()
        }))
    }

    async fn recall(&self, query: RecallQuery) -> HeliosResult<Vec<Episode>> {
        // D-02 invariant — session-scope enforced here regardless of
        // `query.filter`. Caller filter is ignored by the dev fallback per
        // D-06 ("minimum-to-pass"); a real filter parser would duplicate
        // LunarisPort's DSL. Dev callers needing fine-grained recall plug
        // in a real Lunaris.
        let matched: Vec<Episode> = {
            let eps = self.lock_episodes()?;
            let bs = self.lock_by_session()?;
            let ids = bs.get(&query.session_id).cloned().unwrap_or_default();
            let mut out: Vec<Episode> = ids
                .into_iter()
                .filter_map(|id| eps.get(&id).cloned())
                .filter(|e| Self::session_scope_match(&e.source, &query.session_id))
                .collect();
            out.sort_by(|a, b| b.hlc.cmp(&a.hlc));
            out
        };
        let top_k = query.top_k.max(1) as usize;
        let truncated: Vec<Episode> = matched.into_iter().take(top_k).collect();
        // No EventSink here — dev port is minimalist; recall-event emission
        // is a production-path concern wired through LunarisPort.
        Ok(truncated)
    }

    async fn compact(&self, _session_id: SessionId) -> HeliosResult<CompactionReport> {
        // D-06: no-op in the dev fallback.
        Ok(CompactionReport::default())
    }

    async fn as_of(&self, session_id: SessionId, hlc: HlcStamp) -> HeliosResult<Vec<Episode>> {
        let matched: Vec<Episode> = {
            let eps = self.lock_episodes()?;
            let bs = self.lock_by_session()?;
            let ids = bs.get(&session_id).cloned().unwrap_or_default();
            let mut out: Vec<Episode> = ids
                .into_iter()
                .filter_map(|id| eps.get(&id).cloned())
                .filter(|e| Self::session_scope_match(&e.source, &session_id))
                .filter(|e| e.hlc <= hlc)
                .collect();
            out.sort_by(|a, b| b.hlc.cmp(&a.hlc));
            out
        };
        Ok(matched)
    }
}

#[cfg(test)]
mod tests {
    //! GREEN-phase tests. Per CLAUDE.md test carve-out, `.expect()` is
    //! permitted inside `#[cfg(test)]` modules.

    use super::InMemoryPort;
    use helios_core::{
        event::AgentEvent,
        id::{PlanNodeId, SessionId},
        memory::RecallQuery,
        traits::MemoryPort,
    };
    use std::sync::{Arc, Mutex as StdMutex};
    use tracing::Level;
    use tracing_subscriber::layer::SubscriberExt;

    fn plan_event() -> AgentEvent {
        AgentEvent::PlanStep {
            node_id: PlanNodeId::new(),
            summary: "dev-fallback test event".into(),
            parent: None,
        }
    }

    #[tokio::test]
    async fn round_trip_project_then_recall() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let _lsn = port.project(sid, &plan_event()).await.expect("project");
        let hits = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall");
        assert_eq!(hits.len(), 1, "expected one episode round-trip");
    }

    #[tokio::test]
    async fn session_scope_is_respected() {
        // D-02 invariant — advisor insisted this hold in InMemoryPort too.
        let port = InMemoryPort::new();
        let s1 = SessionId::new();
        let s2 = SessionId::new();
        port.project(s1, &plan_event()).await.expect("project s1");
        // S2 must see NOTHING of S1.
        let hits_s2 = port
            .recall(RecallQuery {
                session_id: s2,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall s2");
        assert!(hits_s2.is_empty(), "S2 leaked S1 episodes: {hits_s2:?}");
        // S1 sees its own.
        let hits_s1 = port
            .recall(RecallQuery {
                session_id: s1,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall s1");
        assert_eq!(hits_s1.len(), 1);
    }

    #[tokio::test]
    async fn budget_truncation_fits_under_limit() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        for _ in 0..5 {
            port.project(sid, &plan_event()).await.expect("project");
        }
        let bounded = port.build_context(sid, 20).await.expect("build_context");
        // Each plan_event JSON serializes to ~80+ bytes (~20+ tokens). Budget
        // 20 fits at most 1 episode.
        assert!(
            bounded.len() <= 1,
            "expected ≤1 at budget=20, got {}",
            bounded.len()
        );
    }

    #[tokio::test]
    async fn as_of_returns_episodes_before_hlc() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        // Construct 3 episodes with known HLCs by projecting in sequence.
        // The AtomicU64 counter advances by 1 per project, so counter values
        // are strictly monotonic — ordering holds even when wall_ms ties.
        let _a = port.project(sid, &plan_event()).await.expect("project a");
        let _b = port.project(sid, &plan_event()).await.expect("project b");
        let _c = port.project(sid, &plan_event()).await.expect("project c");
        let all = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall all");
        // Sorted descending by HLC — all[0] is c, all[1] is b, all[2] is a.
        assert_eq!(all.len(), 3);
        let b_hlc = all[1].hlc;
        let prior = port.as_of(sid, b_hlc).await.expect("as_of b_hlc");
        // as_of is "<=", so it includes b and a (but not c).
        assert_eq!(
            prior.len(),
            2,
            "expected 2 episodes at/before b's hlc, got {prior:?}"
        );
    }

    #[tokio::test]
    async fn compact_is_noop_per_d06() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        port.project(sid, &plan_event()).await.expect("project");
        let report = port.compact(sid).await.expect("compact");
        assert_eq!(
            report,
            helios_core::memory::CompactionReport::default(),
            "D-06 compact must be a no-op"
        );
        // Side-effect check: episode still present after compact.
        let after = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
            })
            .await
            .expect("recall after compact");
        assert_eq!(after.len(), 1, "compact must not delete episodes");
    }

    #[tokio::test]
    async fn warn_log_emitted_on_construction() {
        // Capture tracing events via a custom Layer impl.
        #[derive(Default, Clone)]
        struct CaptureLayer {
            records: Arc<StdMutex<Vec<(Level, String, String)>>>,
        }

        impl<S> tracing_subscriber::Layer<S> for CaptureLayer
        where
            S: tracing::Subscriber,
        {
            fn on_event(
                &self,
                event: &tracing::Event<'_>,
                _ctx: tracing_subscriber::layer::Context<'_, S>,
            ) {
                let meta = event.metadata();
                let level = *meta.level();
                let target = meta.target().to_string();
                let mut visitor = MessageVisitor(String::new());
                event.record(&mut visitor);
                self.records
                    .lock()
                    .expect("poisoned records")
                    .push((level, target, visitor.0));
            }
        }

        struct MessageVisitor(String);
        impl tracing::field::Visit for MessageVisitor {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                if field.name() == "message" {
                    self.0 = value.to_string();
                }
            }
        }

        let layer = CaptureLayer::default();
        let records = layer.records.clone();
        let subscriber = tracing_subscriber::registry().with(layer);
        tracing::subscriber::with_default(subscriber, || {
            let _port = InMemoryPort::new();
        });
        let recs = records.lock().expect("poisoned");
        assert!(
            recs.iter().any(|(lvl, target, msg)| {
                *lvl == Level::WARN
                    && target == "helios-memory"
                    && msg.contains("InMemoryPort in use — degraded dev mode")
            }),
            "expected WARN with target=helios-memory and 'InMemoryPort in use' message; got: {recs:?}"
        );
    }

    #[tokio::test]
    async fn lsn_is_monotonic_across_projects() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let a = port.project(sid, &plan_event()).await.expect("project a");
        let b = port.project(sid, &plan_event()).await.expect("project b");
        let c = port.project(sid, &plan_event()).await.expect("project c");
        assert!(a < b, "a should be < b");
        assert!(b < c, "b should be < c");
    }
}
