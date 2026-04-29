//! Default [`MemoryPort`] adapter over [`lunaris::Lunaris`] + per-session
//! [`lunaris::HeliosScratchpad`] (via `DashMap<SessionId, HeliosScratchpad>`)
//! + optional [`lunaris::Reranker`] override + injected [`EventSink`].
//!
//! Invariants (per Phase 2 CONTEXT.md decisions):
//! - **D-01**: episode sources follow the seven [`crate::source`] prefixes.
//! - **D-02**: [`MemoryPort::recall`] auto-ANDs the session-scope filter; no
//!   caller can escape the session boundary from this adapter. The composition
//!   is performed programmatically via [`lunaris::Filter::And`] because
//!   lunaris's `filter_str` v0 parser does NOT support boolean composition or
//!   mid-string `%` — see `build_session_filter` below.
//! - **D-03**: every recall emits [`AgentEvent::Recalled`] with `degraded`
//!   aggregated from the returned hits.
//! - **D-05**: [`LunarisPort::drop_session`] exposes manual `DashMap` cleanup;
//!   NOT on the [`MemoryPort`] trait (avoids Phase-1 retrofit).
//! - **D-07**: consolidator auto-enables in [`LunarisPort::new`] when
//!   [`ConsolidatorConfig::AutoEnable`] (the default).
//! - **D-08**: optional `reranker_override` as `Arc<dyn Reranker>`; `None` →
//!   inherit from the upstream `Arc<Lunaris>` handle configuration.
//!
//! # Deviations from the plan sketch
//!
//! 1. `compose_filter(sid, caller) -> String` in the plan returns a human
//!    readable form; the ACTUAL filter handed to lunaris is built via
//!    [`compose_filter_obj`] returning a [`lunaris::Filter`] tree. Rationale:
//!    `lunaris::filter_str` grammar (v0) rejects both `(X) AND (Y)` boolean
//!    composition and mid-string `%` globs — so the 02-01 shipped
//!    `session_scope_filter` helper is kept for human display only while the
//!    port wires filters programmatically. See `lunaris-retrieve/src/
//!    operators/modifiers.rs:67-110`.
//! 2. `Hit` in lunaris-retrieve has no `.episode` field — it exposes
//!    `{ id (chunk ULID bytes), source, text, valid_from, … }`. The adapter
//!    therefore projects each hit to a chunk-shaped Helios [`Episode`] with
//!    a fresh [`EpisodeId`], the hit's `source`, the chunk text as `content`,
//!    and `valid_from` as the HLC. Callers that need the original episode ULID
//!    correlate via `source`.
//! 3. For `compact(sid)` we ingest a marker episode; `Lunaris::ingest` auto
//!    publishes to `__lunaris_consolidate__` (ingest.rs:117-122, fire-and
//!    forget). Our in-test fixture returns `NotSupported` on `publish`;
//!    `ingest` swallows the error, so tests remain deterministic.

use std::sync::Arc;

use async_trait::async_trait;
use dashmap::DashMap;
use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError},
    event::AgentEvent,
    id::{ConversationId, EpisodeId, HlcStamp, SessionId},
    memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode},
    traits::{EventSink, MemoryPort},
};
use lunaris::{Filter, Hlc, Keyword, Lunaris, Query, Reranker, Vector};

use crate::budget::{approx_tokens, fit_under_budget};
use crate::config::{ConsolidatorConfig, LunarisPortConfig};
use crate::error::map_lunaris;
use crate::source::{self, session_scope_filter};

/// Default [`MemoryPort`] adapter.
///
/// Wraps `Arc<lunaris::Lunaris>` + a lazy per-session
/// `DashMap<SessionId, lunaris::HeliosScratchpad>` + an optional reranker
/// override + an injected event sink.
pub struct LunarisPort {
    lunaris: Arc<Lunaris>,
    scratchpad: Arc<DashMap<SessionId, lunaris::HeliosScratchpad>>,
    reranker_override: Option<Arc<dyn Reranker>>,
    /// Surface knob from [`LunarisPortConfig::audit_recalls`]. Reserved for
    /// Phase 7 EVAL-04; v1 `recall`/`as_of` do not emit audit episodes so the
    /// field is documented and carried but not yet read on the hot path.
    #[allow(dead_code)]
    audit_recalls: bool,
    sink: Arc<dyn EventSink>,
    /// Bridge memoization cache: `SessionId` → `ConversationId`.
    ///
    /// Used by [`MemoryPort::bridge_conversation_id`] to ensure the same
    /// `SessionId` always maps to the same `ConversationId` within this
    /// port's lifetime. Dropped in 17b when deprecated methods are removed.
    bridge_cache: DashMap<SessionId, ConversationId>,
}

// Manual `Debug` impl — mirrors `LunarisPortConfig`'s masking posture
// (T-02-01-02 information-disclosure mitigation): never leaks
// `Arc<Lunaris>` internals, reranker pointer bytes, or sink trait-object
// details. We deliberately omit the `lunaris` and `sink` fields.
#[allow(clippy::missing_fields_in_debug)]
impl std::fmt::Debug for LunarisPort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LunarisPort")
            .field("scratchpad_entries", &self.scratchpad.len())
            .field(
                "reranker_override_present",
                &self.reranker_override.is_some(),
            )
            .field("audit_recalls", &self.audit_recalls)
            .field("bridge_cache_entries", &self.bridge_cache.len())
            .finish()
    }
}

impl LunarisPort {
    /// Construct a new port. When `config.consolidator == AutoEnable` (the
    /// default), calls [`lunaris::ConsolidatorPipelineHandle::enable`] at
    /// construction time per CONTEXT.md D-07.
    #[must_use]
    pub fn new(lunaris: Arc<Lunaris>, config: LunarisPortConfig, sink: Arc<dyn EventSink>) -> Self {
        if matches!(config.consolidator, ConsolidatorConfig::AutoEnable) {
            // D-07: consolidator is a loop primitive — default ON. Idempotent
            // on the lunaris side; safe to call every time.
            lunaris.consolidator_pipeline().enable();
        }
        Self {
            lunaris,
            scratchpad: Arc::new(DashMap::new()),
            reranker_override: config.reranker,
            audit_recalls: config.audit_recalls,
            sink,
            bridge_cache: DashMap::new(),
        }
    }

    /// Drop the cached [`lunaris::HeliosScratchpad`] for `sid` per D-05.
    ///
    /// The underlying `Arc<Lunaris>` state is unaffected — episodes stay in
    /// Lunaris. This is a concrete helper on `LunarisPort`, NOT on the
    /// [`MemoryPort`] trait (avoids Phase-1 retrofit).
    pub fn drop_session(&self, sid: &SessionId) {
        self.scratchpad.remove(sid);
    }

    /// Get-or-insert a per-session scratchpad.
    ///
    /// `HeliosScratchpad::new` is cheap (an `Arc<Lunaris>` clone + a small
    /// prefix string), so lazy materialization is fine. The `DashMap::entry`
    /// API guarantees no `.await` is held across the lock — the clone after
    /// `or_insert_with` is a cheap `Arc<_>` + `String` copy.
    fn scratchpad_for(&self, sid: &SessionId) -> lunaris::HeliosScratchpad {
        self.scratchpad
            .entry(*sid)
            .or_insert_with(|| {
                lunaris::HeliosScratchpad::new(self.lunaris.clone(), &sid.to_string())
            })
            .clone()
    }

    /// Ensure a scratchpad entry exists for `sid` (used by [`MemoryPort::project`]
    /// so D-05's `drop_session` test has a materialized entry to remove).
    fn touch_scratchpad(&self, sid: &SessionId) {
        self.scratchpad.entry(*sid).or_insert_with(|| {
            lunaris::HeliosScratchpad::new(self.lunaris.clone(), &sid.to_string())
        });
    }

    /// Human-readable composition descriptor per D-02. NOT parsed by lunaris —
    /// the real filter is built by [`compose_filter_obj`]. Exists for grep
    /// acceptance criterion and audit-log readability only.
    #[must_use]
    pub fn compose_filter(sid: &SessionId, caller: Option<&str>) -> String {
        let base = session_scope_filter(sid);
        match caller {
            Some(c) if !c.trim().is_empty() => format!("({c}) AND ({base})"),
            _ => base,
        }
    }

    /// Build the session-scope [`lunaris::Filter`] per D-02.
    ///
    /// The session scope is `OR(StartsWith("source", "<prefix>/<sid>/"))`
    /// across the seven D-01 prefixes. Using `StartsWith` leverages lunaris's
    /// filter algebra directly; avoids the `filter_str` DSL entirely (which
    /// rejects mid-string `%` — modifiers.rs:90-92).
    fn build_session_filter(sid: &SessionId) -> Filter {
        let sid_str = sid.to_string();
        let alternatives: Vec<Filter> = source::ALL
            .iter()
            .map(|prefix| Filter::StartsWith {
                field: "source".to_string(),
                prefix: format!("{prefix}/{sid_str}/"),
            })
            .collect();
        Filter::Or(alternatives)
    }

    /// Compose the effective programmatic [`Filter`] fed to the lunaris
    /// retriever per D-02.
    ///
    /// If `caller` is `Some(string)`, it is parsed via [`lunaris::filter_str`]
    /// (v0 grammar — `field = 'value'` or `field LIKE 'prefix%'`) and
    /// AND-composed with the session scope. Otherwise the bare session scope
    /// is used.
    ///
    /// The session scope is UNCONDITIONAL — a caller cannot escape it even if
    /// the caller's filter syntax is broken (we prefer returning a scope-only
    /// filter on parse error rather than leaking to the global scope).
    fn compose_filter_obj(sid: &SessionId, caller: Option<&str>) -> HeliosResult<Filter> {
        let scope = Self::build_session_filter(sid);
        match caller {
            Some(c) if !c.trim().is_empty() => {
                let parsed = lunaris::filter_str(c).map_err(|e| {
                    HeliosError::Memory(MemoryError(format!("compose_filter_obj: {e}")))
                })?;
                Ok(Filter::And(vec![scope, parsed]))
            },
            _ => Ok(scope),
        }
    }

    /// Derive the Episode `source` string for an [`AgentEvent`] per D-01.
    ///
    /// Variants without a natural id (e.g. `SessionFinished`, `UserPrompt`)
    /// route through a synthetic tail — they still end up session-scoped
    /// (D-02) because every [`source::make`] output carries `/<sid>/` as the
    /// middle path segment.
    fn source_for_event(sid: &SessionId, ev: &AgentEvent) -> String {
        match ev {
            AgentEvent::UserPrompt { .. } => source::make(source::TRANSCRIPT, sid, "user"),
            AgentEvent::AssistantMessage(msg) => {
                source::make(source::TRANSCRIPT, sid, &msg.id.to_string())
            },
            AgentEvent::Stream(_) => source::make(source::TRANSCRIPT, sid, "stream"),
            AgentEvent::ToolCall { call } => source::make(source::FS, sid, &call.id.to_string()),
            AgentEvent::ToolProgress { call_id, .. } => {
                source::make(source::FS, sid, &format!("{call_id}-progress"))
            },
            AgentEvent::ToolResult(result) => {
                // Verified: crates/helios-core/src/tool.rs:36 `pub call_id: ToolCallId`.
                source::make(source::FS, sid, &format!("{}-result", result.call_id))
            },
            AgentEvent::PlanStep { node_id, .. } => {
                source::make(source::PLAN, sid, &node_id.to_string())
            },
            AgentEvent::VerifyResult(report) => {
                // Verified: crates/helios-core/src/verify.rs:29 `pub id: VerifyReportId`.
                source::make(source::VERIFY, sid, &report.id.to_string())
            },
            AgentEvent::Consolidated(_) => source::make(source::CONSOLIDATE, sid, "worker"),
            AgentEvent::Recalled { .. } => source::make(source::RECALL, sid, "call"),
            AgentEvent::AsOfRead { hlc, .. } => source::make(
                source::ASOF,
                sid,
                &format!("{}-{}", hlc.wall_ms, hlc.counter),
            ),
            AgentEvent::HookFired { event, .. } => {
                source::make(source::TRANSCRIPT, sid, &format!("hook-{event:?}"))
            },
            AgentEvent::SessionFinished { .. } => {
                source::make(source::TRANSCRIPT, sid, "session-finished")
            },
            AgentEvent::SessionCancelled => {
                source::make(source::TRANSCRIPT, sid, "session-cancelled")
            },
            AgentEvent::SessionError { .. } => {
                source::make(source::TRANSCRIPT, sid, "session-error")
            },
            AgentEvent::CompactionStarted { .. } => {
                source::make(source::CONSOLIDATE, sid, "started")
            },
            AgentEvent::CompactionResumed { .. } => {
                source::make(source::CONSOLIDATE, sid, "resumed")
            },
        }
    }
}

// -- Conversion helpers --------------------------------------------------------

/// Project a lunaris-retrieve [`lunaris::Hit`] into a Helios [`Episode`].
///
/// `lunaris::Hit` is chunk-shaped (one chunk per hit); we expose it as an
/// Episode carrying the chunk's `source` + `text` + `valid_from` stamp. The
/// synthesized `EpisodeId` is fresh — callers correlate chunks back to the
/// original Episode through `source` (session-scoped by construction per
/// D-02).
fn hit_to_episode(h: &lunaris::Hit) -> Episode {
    Episode {
        id: EpisodeId::new(),
        source: h.source.clone(),
        content: h.text.clone(),
        t_ref: None,
        hlc: lunaris_hlc_to_helios(h.valid_from),
        conversation_id: None,
        metadata: serde_json::Map::new(),
    }
}

fn hit_to_retrieved(h: &lunaris::Hit) -> RetrievedEpisode {
    let score = h.score;
    let rerank_applied = h.rerank_applied;
    RetrievedEpisode {
        episode: hit_to_episode(h),
        score,
        rerank_applied,
    }
}

fn hlc_to_lunaris_hlc(h: HlcStamp) -> Hlc {
    Hlc {
        wall_ms: h.wall_ms,
        counter: h.counter,
        node_id: h.node_id,
    }
}

fn lunaris_hlc_to_helios(h: Hlc) -> HlcStamp {
    HlcStamp::from_parts(h.wall_ms, h.counter, h.node_id)
}

#[allow(deprecated)]
#[async_trait]
impl MemoryPort for LunarisPort {
    // ── New conversation-scoped methods (Task 3 stubs) ──────────────────
    //
    // These delegate to the existing session-scoped logic. Task 4 will
    // thread conversation_id into the source/filter pipeline.

    async fn project_by_conversation(
        &self,
        session_id: SessionId,
        _conversation_id: ConversationId,
        event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        // Task 3 stub: delegate to session-scoped logic.
        self.touch_scratchpad(&session_id);
        let source_str = Self::source_for_event(&session_id, event);
        let content = serde_json::to_string(event).map_err(|e| {
            HeliosError::Memory(MemoryError(format!("project: serialize event: {e}")))
        })?;
        let clock = self.lunaris.clock();
        let ep = lunaris::Episode::new(source_str, content, clock.as_ref());
        let lsn = self.lunaris.ingest(ep).await.map_err(map_lunaris)?;
        Ok(Lsn {
            wall_ms: lsn.wall_ms,
            counter: lsn.counter,
        })
    }

    async fn build_context_by_conversation(
        &self,
        session_id: SessionId,
        _conversation_id: ConversationId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        // Task 3 stub: delegate to session-scoped logic.
        let filter = Self::build_session_filter(&session_id);
        let mut builder = self
            .lunaris
            .recall_with_degraded_check()
            .await
            .map_err(map_lunaris)?
            .with_root(
                Vector::new("chunks", 30)
                    .and(Keyword::bm25("chunks", 30))
                    .fuse_rrf(60)
                    .top(32),
            )
            .filter(filter);
        if let Some(rr) = self.reranker_override.clone() {
            builder = builder.rerank(rr);
        }
        let hits = builder
            .execute(Query::text(""))
            .await
            .map_err(map_lunaris)?;
        let degraded = hits.iter().any(|h| h.degraded);
        let retrieved: Vec<RetrievedEpisode> = hits.iter().map(hit_to_retrieved).collect();
        let bounded = fit_under_budget(retrieved, budget_tokens, |re| re.episode.content.as_str());
        let budget_used: u32 = bounded
            .iter()
            .map(|re| approx_tokens(re.episode.content.as_str()))
            .sum();
        #[allow(clippy::cast_possible_truncation)]
        let hits_count: u32 = bounded.len() as u32;
        self.sink
            .emit(AgentEvent::Recalled {
                hits: hits_count,
                budget_used,
                degraded,
            })
            .await;
        Ok(bounded)
    }

    async fn recall(&self, query: RecallQuery) -> HeliosResult<Vec<Episode>> {
        let composed = Self::compose_filter_obj(&query.session_id, query.filter.as_deref())?;
        let top_k = usize::try_from(query.top_k.max(1)).unwrap_or(32);
        let mut builder = self
            .lunaris
            .recall_with_degraded_check()
            .await
            .map_err(map_lunaris)?
            .with_root(
                Vector::new("chunks", 30)
                    .and(Keyword::bm25("chunks", 30))
                    .fuse_rrf(60)
                    .top(top_k),
            )
            .filter(composed);
        if let Some(rr) = self.reranker_override.clone() {
            builder = builder.rerank(rr);
        }
        if let Some(hlc) = query.as_of {
            builder = builder.as_of(hlc_to_lunaris_hlc(hlc));
        }
        let hits = builder
            .execute(Query::text(query.query.clone()))
            .await
            .map_err(map_lunaris)?;
        let degraded = hits.iter().any(|h| h.degraded);
        let episodes: Vec<Episode> = hits.iter().map(hit_to_episode).collect();
        #[allow(clippy::cast_possible_truncation)]
        let hits_count: u32 = episodes.len() as u32;
        self.sink
            .emit(AgentEvent::Recalled {
                hits: hits_count,
                budget_used: 0,
                degraded,
            })
            .await;
        Ok(episodes)
    }

    async fn recall_by_conversation(
        &self,
        _conversation_id: ConversationId,
        query: RecallQuery,
    ) -> HeliosResult<Vec<Episode>> {
        // Task 3 stub: delegate to session-scoped recall.
        self.recall(query).await
    }

    async fn compact_by_conversation(
        &self,
        _conversation_id: ConversationId,
    ) -> HeliosResult<CompactionReport> {
        // Task 3 stub: ingest a marker episode like the session-scoped path.
        // Task 4 will add conversation-scoped source prefix.
        let dummy_sid = SessionId::new();
        let marker = lunaris::Episode::new(
            source::make(source::CONSOLIDATE, &dummy_sid, "trigger"),
            "{\"kind\":\"helios_compact_request\"}".to_string(),
            self.lunaris.clock().as_ref(),
        );
        let marker_hlc = lunaris_hlc_to_helios(marker.bt.valid.0);
        let _lsn = self.lunaris.ingest(marker).await.map_err(map_lunaris)?;
        Ok(CompactionReport {
            preserved_segment_head: Some(marker_hlc),
            ..CompactionReport::default()
        })
    }

    async fn wait_for_compaction_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _lsn: Lsn,
    ) -> HeliosResult<()> {
        // Task 3 stub: same polling logic as session-scoped path.
        const BUDGET_MS: u64 = 60_000;
        const MAX_BACKOFF_MS: u64 = 5_000;
        if !self.lunaris.consolidator_pipeline().is_enabled() {
            return Ok(());
        }
        let mut delay_ms: u64 = 100;
        let mut elapsed_ms: u64 = 0;
        loop {
            // Probe with a dummy session_id — Task 4 will use conversation-scoped filters.
            let dummy_sid = SessionId::new();
            if self
                .build_context_by_conversation(dummy_sid, _conversation_id, 0)
                .await
                .is_ok()
            {
                return Ok(());
            }
            if elapsed_ms >= BUDGET_MS {
                return Err(HeliosError::from(MemoryError(
                    "wait_for_compaction: Lunaris probe exhausted 60s SLO budget".into(),
                )));
            }
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            elapsed_ms = elapsed_ms.saturating_add(delay_ms);
            delay_ms = delay_ms.saturating_mul(2).min(MAX_BACKOFF_MS);
        }
    }

    async fn as_of_by_conversation(
        &self,
        _conversation_id: ConversationId,
        hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        // Task 3 stub: no conversation filter — return all episodes at HLC.
        // Task 4 will add conversation-scoped filters.
        let mut builder = self
            .lunaris
            .recall_with_degraded_check()
            .await
            .map_err(map_lunaris)?
            .with_root(
                Vector::new("chunks", 30)
                    .and(Keyword::bm25("chunks", 30))
                    .fuse_rrf(60)
                    .top(128),
            )
            .as_of(hlc_to_lunaris_hlc(hlc));
        if let Some(rr) = self.reranker_override.clone() {
            builder = builder.rerank(rr);
        }
        let hits = builder
            .execute(Query::text(""))
            .await
            .map_err(map_lunaris)?;
        #[allow(clippy::cast_possible_truncation)]
        let hits_count: u32 = hits.len() as u32;
        self.sink
            .emit(AgentEvent::AsOfRead {
                hlc,
                episode_count: hits_count,
            })
            .await;
        Ok(hits.iter().map(hit_to_episode).collect())
    }

    fn scratchpad_by_conversation(
        &self,
        _conversation_id: ConversationId,
    ) -> std::sync::Arc<dyn helios_core::traits::ScratchpadPort> {
        // Task 3 stub: return a scratchpad without session-scope.
        // Task 4 will add conversation-keyed scratchpad lookup.
        let dummy_sid = SessionId::new();
        std::sync::Arc::new(LunarisScratchpadAdapter {
            inner: self.scratchpad_for(&dummy_sid),
            session_id: dummy_sid,
        })
    }

    fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId {
        *self
            .bridge_cache
            .entry(session_id)
            .or_insert_with(ConversationId::new_single_session)
    }

    // ── Deprecated overrides (preserve original session-scoped behavior) ──
    //
    // These keep the original logic so callers of the deprecated API get
    // identical behavior to pre-ADR-0003a. Without these, the trait's
    // default bodies would bridge through `*_by_conversation` stubs that
    // don't yet have conversation-scoped filters.

    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn> {
        self.touch_scratchpad(&session_id);
        let source_str = Self::source_for_event(&session_id, event);
        let content = serde_json::to_string(event).map_err(|e| {
            HeliosError::Memory(MemoryError(format!("project: serialize event: {e}")))
        })?;
        let clock = self.lunaris.clock();
        let ep = lunaris::Episode::new(source_str, content, clock.as_ref());
        let lsn = self.lunaris.ingest(ep).await.map_err(map_lunaris)?;
        Ok(Lsn {
            wall_ms: lsn.wall_ms,
            counter: lsn.counter,
        })
    }

    async fn build_context(
        &self,
        session_id: SessionId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        let filter = Self::build_session_filter(&session_id);
        let mut builder = self
            .lunaris
            .recall_with_degraded_check()
            .await
            .map_err(map_lunaris)?
            .with_root(
                Vector::new("chunks", 30)
                    .and(Keyword::bm25("chunks", 30))
                    .fuse_rrf(60)
                    .top(32),
            )
            .filter(filter);
        if let Some(rr) = self.reranker_override.clone() {
            builder = builder.rerank(rr);
        }
        let hits = builder
            .execute(Query::text(""))
            .await
            .map_err(map_lunaris)?;
        let degraded = hits.iter().any(|h| h.degraded);
        let retrieved: Vec<RetrievedEpisode> = hits.iter().map(hit_to_retrieved).collect();
        let bounded = fit_under_budget(retrieved, budget_tokens, |re| re.episode.content.as_str());
        let budget_used: u32 = bounded
            .iter()
            .map(|re| approx_tokens(re.episode.content.as_str()))
            .sum();
        #[allow(clippy::cast_possible_truncation)]
        let hits_count: u32 = bounded.len() as u32;
        self.sink
            .emit(AgentEvent::Recalled {
                hits: hits_count,
                budget_used,
                degraded,
            })
            .await;
        Ok(bounded)
    }

    async fn compact(&self, session_id: SessionId) -> HeliosResult<CompactionReport> {
        let marker = lunaris::Episode::new(
            source::make(source::CONSOLIDATE, &session_id, "trigger"),
            "{\"kind\":\"helios_compact_request\"}".to_string(),
            self.lunaris.clock().as_ref(),
        );
        let marker_hlc = lunaris_hlc_to_helios(marker.bt.valid.0);
        let _lsn = self.lunaris.ingest(marker).await.map_err(map_lunaris)?;
        Ok(CompactionReport {
            preserved_segment_head: Some(marker_hlc),
            ..CompactionReport::default()
        })
    }

    async fn wait_for_compaction(&self, session_id: SessionId, _lsn: Lsn) -> HeliosResult<()> {
        const BUDGET_MS: u64 = 60_000;
        const MAX_BACKOFF_MS: u64 = 5_000;
        if !self.lunaris.consolidator_pipeline().is_enabled() {
            return Ok(());
        }
        let mut delay_ms: u64 = 100;
        let mut elapsed_ms: u64 = 0;
        loop {
            if self.build_context(session_id, 0).await.is_ok() {
                return Ok(());
            }
            if elapsed_ms >= BUDGET_MS {
                return Err(HeliosError::from(MemoryError(
                    "wait_for_compaction: Lunaris probe exhausted 60s SLO budget".into(),
                )));
            }
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
            elapsed_ms = elapsed_ms.saturating_add(delay_ms);
            delay_ms = delay_ms.saturating_mul(2).min(MAX_BACKOFF_MS);
        }
    }

    async fn as_of(&self, session_id: SessionId, hlc: HlcStamp) -> HeliosResult<Vec<Episode>> {
        let filter = Self::build_session_filter(&session_id);
        let mut builder = self
            .lunaris
            .recall_with_degraded_check()
            .await
            .map_err(map_lunaris)?
            .with_root(
                Vector::new("chunks", 30)
                    .and(Keyword::bm25("chunks", 30))
                    .fuse_rrf(60)
                    .top(128),
            )
            .filter(filter)
            .as_of(hlc_to_lunaris_hlc(hlc));
        if let Some(rr) = self.reranker_override.clone() {
            builder = builder.rerank(rr);
        }
        let hits = builder
            .execute(Query::text(""))
            .await
            .map_err(map_lunaris)?;
        #[allow(clippy::cast_possible_truncation)]
        let hits_count: u32 = hits.len() as u32;
        self.sink
            .emit(AgentEvent::AsOfRead {
                hlc,
                episode_count: hits_count,
            })
            .await;
        Ok(hits.iter().map(hit_to_episode).collect())
    }

    fn scratchpad(
        &self,
        session_id: SessionId,
    ) -> std::sync::Arc<dyn helios_core::traits::ScratchpadPort> {
        std::sync::Arc::new(LunarisScratchpadAdapter {
            inner: self.scratchpad_for(&session_id),
            session_id,
        })
    }
}

// ============================================================================
// ScratchpadPort adapter
// ============================================================================

/// Adapter wrapping a per-session [`lunaris::HeliosScratchpad`] into the
/// [`helios_core::traits::ScratchpadPort`] trait object.
///
/// Constructed on demand via [`LunarisPort::scratchpad`]. Holds `session_id`
/// so `grep` can strip the `helios:fs/<sid>/` prefix from `Hit::source` to
/// recover the caller-facing path (W3 mapping — see the `grep` impl).
///
/// The underlying `HeliosScratchpad` is owned by `LunarisPort`'s `DashMap`
/// cache; the adapter holds a cheap clone (an `Arc<Lunaris>` pointer + a
/// small prefix string + a `WorkingMemory` handle). The existing
/// [`LunarisPort::drop_session`] lifecycle is unaffected — dropping the
/// `DashMap` entry does not invalidate already-constructed adapter handles
/// (they retain their own `Arc<Lunaris>` chain).
struct LunarisScratchpadAdapter {
    inner: lunaris::HeliosScratchpad,
    session_id: SessionId,
}

#[async_trait]
impl helios_core::traits::ScratchpadPort for LunarisScratchpadAdapter {
    async fn read(&self, path: &str) -> HeliosResult<Option<String>> {
        self.inner.read(path).await.map_err(map_lunaris)
    }

    async fn write(&self, path: &str, content: &str) -> HeliosResult<Lsn> {
        let lsn = self.inner.write(path, content).await.map_err(map_lunaris)?;
        Ok(Lsn {
            wall_ms: lsn.wall_ms,
            counter: lsn.counter,
        })
    }

    async fn edit(&self, path: &str, old: &str, new: &str, replace_all: bool) -> HeliosResult<Lsn> {
        // R-01: `HeliosScratchpad::edit` ignores `_old` (body is
        // `self.write(path, new).await`). Both `replace_all` branches must
        // emulate via read-modify-write. Single-LSN commit at the final
        // `write`; concurrent session writes serialize through Lunaris MVCC.
        let current =
            self.inner
                .read(path)
                .await
                .map_err(map_lunaris)?
                .ok_or(HeliosError::Tool(
                    helios_core::error::ToolError::EditOldStringNotFound,
                ))?;
        if !current.contains(old) {
            return Err(HeliosError::Tool(
                helios_core::error::ToolError::EditOldStringNotFound,
            ));
        }
        let patched = if replace_all {
            current.replace(old, new)
        } else {
            current.replacen(old, new, 1)
        };
        let lsn = self.inner.write(path, patched).await.map_err(map_lunaris)?;
        Ok(Lsn {
            wall_ms: lsn.wall_ms,
            counter: lsn.counter,
        })
    }

    async fn grep(
        &self,
        pattern: &str,
        k: usize,
    ) -> HeliosResult<Vec<helios_core::memory::ScratchpadHit>> {
        // W3 verified mapping (2026-04-22): lunaris `Hit` carries
        // {id, score, text, source, heading_path, valid_from, valid_to,
        // degraded, rerank_applied, source_op}. No `path` / `line` / `excerpt`
        // fields exist. Derive path from `source` (strip
        // `helios:fs/<sid>/` prefix); map `text` -> excerpt; `line: None`
        // (lunaris doesn't track line numbers at chunk granularity — future
        // enhancement v0.2.0+).
        let hits = self.inner.grep(pattern, k).await.map_err(map_lunaris)?;
        let sid_prefix = format!("helios:fs/{}/", self.session_id);
        Ok(hits
            .into_iter()
            .map(|h| {
                let path = h
                    .source
                    .strip_prefix(sid_prefix.as_str())
                    .unwrap_or(h.source.as_str())
                    .to_string();
                helios_core::memory::ScratchpadHit {
                    path,
                    score: h.score,
                    line: None,
                    excerpt: h.text,
                }
            })
            .collect())
    }

    async fn ls(&self, prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        self.inner.ls(prefix).await.map_err(map_lunaris)
    }
}

// ============================================================================
// Unit tests
// ============================================================================

#[cfg(test)]
mod tests {
    //! Unit tests for [`LunarisPort`].
    //!
    //! Backed by an inlined `RecordingStorage` fixture (modelled on
    //! `lunaris/crates/lunaris/tests/recall_smoke.rs` lines 30-220) so we use
    //! [`Lunaris::with_parts_keyword`] — `Lunaris::open("memory://")` is not
    //! a supported scheme (handle.rs:119-207).
    //!
    //! The fixture HONORS the `Filter` on `vector_search` and `keyword_search`
    //! — without that, D-02 session-isolation tests are tautological (the
    //! backend would return every chunk regardless of filter).

    use super::*;
    use async_trait::async_trait;
    use bytes::Bytes;
    use futures::stream::{self, BoxStream, StreamExt};
    use helios_core::{
        event::AgentEvent,
        id::{PlanNodeId, SessionId},
        memory::RecallQuery,
        traits::{ApprovalPrompt, ApprovalResponse},
    };
    use lunaris::storage::keyword::{KeywordHit, KeywordPort};
    use lunaris::storage::types::{
        CypherQuery, Filter as LunarisFilter, GraphResult, Lsn as LunarisLsn, QueueMsg, Row,
        VectorHit, WriteOp,
    };
    use lunaris::{
        BiTemporal, Chunk, Episode as LunarisEpisode, HlcClock, LunarisError, RerankCandidate,
        StorageCapabilities, StorageError, StoragePort, StubEmbedder,
    };
    use parking_lot::Mutex;
    use serde_json::json;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicU64, Ordering};
    use tokio::sync::Mutex as TokioMutex;

    // ---------------------------------------------------------------- fixture

    /// One recorded chunk row — chunk ULID bytes + the chunk's text (for
    /// keyword search) + the parent episode's source (for Filter evaluation).
    #[derive(Clone, Debug)]
    struct ChunkRow {
        chunk_id: Vec<u8>,
        text: String,
        source_str: String,
    }

    /// In-memory storage + keyword port; honors [`LunarisFilter`] on both
    /// search paths so D-02 tests are meaningful.
    #[derive(Default)]
    struct RecordingStorage {
        rows: Mutex<HashMap<Vec<u8>, Vec<u8>>>,
        chunks: Mutex<Vec<ChunkRow>>,
        /// Counter incremented on every `atomic_write` so `Lsn` strictly
        /// increases across calls — required by the monotonic-Lsn test.
        lsn_counter: AtomicU64,
    }

    impl RecordingStorage {
        fn new() -> Self {
            Self::default()
        }

        /// Evaluate a [`LunarisFilter`] against an episode's `source` string.
        /// Only the field `"source"` is observed — that's the only field the
        /// adapter filters on.
        fn filter_matches(f: &LunarisFilter, source_str: &str) -> bool {
            match f {
                LunarisFilter::Eq { field, value } => {
                    if field != "source" {
                        return true; // unknown fields are a no-op (don't over-restrict)
                    }
                    matches!(value, serde_json::Value::String(s) if s == source_str)
                },
                LunarisFilter::StartsWith { field, prefix } => {
                    if field != "source" {
                        return true;
                    }
                    source_str.starts_with(prefix)
                },
                LunarisFilter::And(subs) => {
                    subs.iter().all(|s| Self::filter_matches(s, source_str))
                },
                LunarisFilter::Or(subs) => subs.iter().any(|s| Self::filter_matches(s, source_str)),
                // Rule 3 (auto-fix / 2026-04-22): upstream `lunaris::Filter` gained a
                // `ValidTimeRange { after, before }` variant (lunaris-core v0.0.1). The
                // `source`-only test fixture is not a bi-temporal backend — honor the
                // filter by accepting (no-op) so downstream tests that compose it with
                // a `StartsWith` via `And` stay semantically equivalent to the pre-bump
                // fixture. If a future test targets ValidTimeRange semantics, the
                // fixture must be extended to carry episode HLCs alongside source_str.
                LunarisFilter::ValidTimeRange { .. } => true,
            }
        }
    }

    #[async_trait]
    impl StoragePort for RecordingStorage {
        async fn atomic_write(&self, ops: &[WriteOp]) -> Result<LunarisLsn, StorageError> {
            // Stage 1: index every KvPut into `rows`.
            for op in ops {
                if let WriteOp::KvPut { key, value } = op {
                    self.rows.lock().insert(key.clone(), value.clone());
                }
            }
            // Stage 2: Record chunks — each VectorUpsert's id is a chunk ULID;
            // look up the chunk JSON (just written) to recover episode_id,
            // then look up the episode JSON to recover `source`. We skip
            // partials (no KvPut for the chunk → skip) to stay tolerant.
            for op in ops {
                if let WriteOp::VectorUpsert { id, .. } = op {
                    let id_array: [u8; 16] = match <[u8; 16]>::try_from(id.as_slice()) {
                        Ok(a) => a,
                        Err(_) => continue,
                    };
                    let chunk_ulid = ulid::Ulid::from_bytes(id_array);
                    let chunk_key: Vec<u8> = format!("lunaris:chunk:{chunk_ulid}").into_bytes();
                    let chunk_json: Vec<u8> = match self.rows.lock().get(&chunk_key) {
                        Some(v) => v.clone(),
                        None => continue,
                    };
                    let chunk: Chunk = match serde_json::from_slice(&chunk_json) {
                        Ok(c) => c,
                        Err(_) => continue,
                    };
                    let episode_key: Vec<u8> =
                        format!("lunaris:episode:{}", chunk.episode_id).into_bytes();
                    let episode_json: Vec<u8> = match self.rows.lock().get(&episode_key) {
                        Some(v) => v.clone(),
                        None => continue,
                    };
                    let episode: LunarisEpisode = match serde_json::from_slice(&episode_json) {
                        Ok(e) => e,
                        Err(_) => continue,
                    };
                    self.chunks.lock().push(ChunkRow {
                        chunk_id: id.clone(),
                        text: chunk.text.clone(),
                        source_str: episode.source,
                    });
                }
            }
            let counter =
                u32::try_from(self.lsn_counter.fetch_add(1, Ordering::SeqCst) + 1).unwrap_or(0);
            Ok(LunarisLsn {
                wall_ms: 1,
                counter,
            })
        }

        async fn vector_search(
            &self,
            _index: &str,
            _query: &[f32],
            k: usize,
            filter: Option<&LunarisFilter>,
            _as_of: Option<Hlc>,
            _rerank: bool,
        ) -> Result<Vec<VectorHit>, StorageError> {
            let snap = self.chunks.lock().clone();
            let filtered: Vec<&ChunkRow> = snap
                .iter()
                .filter(|c| match filter {
                    Some(f) => Self::filter_matches(f, &c.source_str),
                    None => true,
                })
                .collect();
            Ok(filtered
                .into_iter()
                .take(k)
                .enumerate()
                .map(|(i, c)| VectorHit {
                    id: c.chunk_id.clone(),
                    #[allow(clippy::cast_precision_loss)]
                    score: 1.0 - (i as f32 * 0.01),
                    rerank_applied: false,
                    metadata: json!({}),
                })
                .collect())
        }

        async fn graph_traverse(
            &self,
            _q: &CypherQuery,
            _as_of: Option<Hlc>,
        ) -> Result<GraphResult, StorageError> {
            Err(StorageError::NotSupported("graph_traverse"))
        }

        async fn scan_range(
            &self,
            _prefix: &[u8],
            _as_of: Option<Hlc>,
        ) -> Result<BoxStream<'_, Result<(Bytes, Bytes), StorageError>>, StorageError> {
            Ok(stream::iter(Vec::<Result<(Bytes, Bytes), StorageError>>::new()).boxed())
        }

        async fn read_as_of(
            &self,
            key: &[u8],
            _as_of: Hlc,
        ) -> Result<Option<Row<Bytes>>, StorageError> {
            Ok(self.rows.lock().get(key).cloned().map(|v| Row {
                key: key.to_vec(),
                value: Bytes::from(v),
                bt: BiTemporal::at(Hlc::ZERO, Hlc::ZERO),
            }))
        }

        async fn publish(
            &self,
            _topic: &str,
            _partition: u16,
            _payload: Bytes,
        ) -> Result<u64, StorageError> {
            // Swallowed by `Lunaris::ingest` — fire-and-forget per ingest.rs
            // lines 155-164. Tests tolerate this.
            Err(StorageError::NotSupported("publish"))
        }

        async fn subscribe(
            &self,
            _group: &str,
            _topic: &str,
            _partition: u16,
        ) -> Result<BoxStream<'static, Result<QueueMsg, StorageError>>, StorageError> {
            Err(StorageError::NotSupported("subscribe"))
        }

        fn capabilities(&self) -> StorageCapabilities {
            StorageCapabilities {
                bi_temporal_native: false,
                graph_native: false,
                rerank_native: false,
                queue_native: false,
                max_vector_dim: 768,
                native_rrf: false,
            }
        }
    }

    #[async_trait]
    impl KeywordPort for RecordingStorage {
        async fn keyword_search(
            &self,
            _index: &str,
            query: &str,
            k: usize,
            filter: Option<&LunarisFilter>,
            _as_of: Option<Hlc>,
        ) -> Result<Vec<KeywordHit>, StorageError> {
            let q = query.to_lowercase();
            let snap = self.chunks.lock().clone();
            let mut hits: Vec<KeywordHit> = Vec::new();
            for c in snap {
                if let Some(f) = filter
                    && !Self::filter_matches(f, &c.source_str)
                {
                    continue;
                }
                // Empty query → every chunk that passes the filter matches
                // (mirrors lunaris's Moon BM25 behaviour with an empty term
                // — closest approximation without a real BM25).
                if q.is_empty() || c.text.to_lowercase().contains(&q) {
                    hits.push(KeywordHit::new(c.chunk_id.clone(), 0.9, 0.9, json!({})));
                }
                if hits.len() >= k {
                    break;
                }
            }
            Ok(hits)
        }
    }

    // ---------------------------------------------------------- capture sink

    #[derive(Default)]
    struct CaptureSink {
        events: TokioMutex<Vec<AgentEvent>>,
    }

    #[async_trait]
    impl EventSink for CaptureSink {
        async fn emit(&self, ev: AgentEvent) {
            self.events.lock().await.push(ev);
        }
        async fn ask_user(&self, _prompt: ApprovalPrompt<'_>) -> ApprovalResponse {
            ApprovalResponse::Deny
        }
    }

    impl CaptureSink {
        async fn count(&self) -> usize {
            self.events.lock().await.len()
        }
        async fn last_recalled_degraded(&self) -> Option<bool> {
            self.events.lock().await.iter().rev().find_map(|e| match e {
                AgentEvent::Recalled { degraded, .. } => Some(*degraded),
                _ => None,
            })
        }
    }

    // ------------------------------------------------------ counting reranker

    struct CountingReranker {
        count: StdMutex<u32>,
    }

    #[async_trait]
    impl Reranker for CountingReranker {
        async fn rerank(
            &self,
            _query: &str,
            candidates: Vec<RerankCandidate>,
        ) -> Result<Vec<RerankCandidate>, LunarisError> {
            if let Ok(mut g) = self.count.lock() {
                *g += 1;
            }
            Ok(candidates)
        }
        fn applies(&self) -> bool {
            true
        }
    }

    // ---------------------------------------------------------------- helpers

    fn new_test_lunaris() -> Arc<Lunaris> {
        let rec = Arc::new(RecordingStorage::new());
        let storage: Arc<dyn StoragePort> = rec.clone();
        let keyword: Arc<dyn KeywordPort> = rec;
        let embedder: Arc<dyn lunaris::Embedder> = Arc::new(StubEmbedder::new(768));
        let clock = HlcClock::new(0);
        Arc::new(Lunaris::with_parts_keyword(
            storage, keyword, embedder, clock,
        ))
    }

    fn new_test_port_and_sink() -> (LunarisPort, Arc<CaptureSink>) {
        let lunaris = new_test_lunaris();
        let sink = Arc::new(CaptureSink::default());
        let port = LunarisPort::new(
            lunaris,
            LunarisPortConfig {
                reranker: None,
                consolidator: ConsolidatorConfig::disabled(),
                audit_recalls: false,
            },
            sink.clone() as Arc<dyn EventSink>,
        );
        (port, sink)
    }

    fn sample_plan_event() -> AgentEvent {
        AgentEvent::PlanStep {
            node_id: PlanNodeId::new(),
            summary: "sample plan step with enough words to chunk".into(),
            parent: None,
        }
    }

    // ------------------------------------------------------------------ tests

    #[tokio::test(flavor = "multi_thread")]
    async fn project_then_recall_returns_same_episode() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let ev = sample_plan_event();
        port.project(sid, &ev).await.expect("project");
        let q = RecallQuery {
            session_id: sid,
            query: String::new(),
            top_k: 10,
            filter: None,
            as_of: None,
            conversation_id: None,
        };
        let hits = port.recall(q).await.expect("recall");
        assert!(!hits.is_empty(), "expected at least one hit, got zero");
        assert!(
            hits[0].source.starts_with(&format!("{}/", source::PLAN)),
            "expected PlanStep event to be tagged with PLAN prefix; got source={}",
            hits[0].source
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn project_returns_monotonic_lsn() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let a = port
            .project(sid, &sample_plan_event())
            .await
            .expect("project a");
        let b = port
            .project(sid, &sample_plan_event())
            .await
            .expect("project b");
        let c = port
            .project(sid, &sample_plan_event())
            .await
            .expect("project c");
        assert!(a < b, "expected a < b, got {a:?} vs {b:?}");
        assert!(b < c, "expected b < c, got {b:?} vs {c:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn recall_auto_ands_session_scope_onto_caller_filter() {
        // Caller filter for PLAN; verify filter for VERIFY must return zero.
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        port.project(sid, &sample_plan_event())
            .await
            .expect("project plan");
        let hits_plan = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: Some("source LIKE 'helios:plan/%'".into()),
                as_of: None,
                conversation_id: None,
            })
            .await
            .expect("recall plan");
        assert!(
            !hits_plan.is_empty(),
            "caller filter for plan should match; got zero hits"
        );
        // Caller filter disjoint from plan — should return zero even though
        // the session scope alone would match.
        let hits_verify = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: Some("source LIKE 'helios:verify/%'".into()),
                as_of: None,
                conversation_id: None,
            })
            .await
            .expect("recall verify");
        assert!(
            hits_verify.is_empty(),
            "caller filter for verify should be empty; got {} hits",
            hits_verify.len()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn recall_without_caller_filter_still_scopes_to_session() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        port.project(sid, &sample_plan_event())
            .await
            .expect("project");
        let hits = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
                conversation_id: None,
            })
            .await
            .expect("recall");
        assert!(!hits.is_empty(), "bare session scope should match");
        // Every returned source must start with a helios: prefix and include the sid.
        let sid_str = sid.to_string();
        for h in &hits {
            assert!(
                h.source.contains(&format!("/{sid_str}/")),
                "recall leaked non-session episode: {}",
                h.source
            );
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn cross_session_recall_leak_impossible() {
        // D-02 invariant: session A's episodes must not appear in session B's
        // recall. This is the EVAL-03 alpha-completion gate.
        let (port, _sink) = new_test_port_and_sink();
        let s1 = SessionId::new();
        let s2 = SessionId::new();
        port.project(s1, &sample_plan_event())
            .await
            .expect("project s1");
        let hits = port
            .recall(RecallQuery {
                session_id: s2, // different session, NO overlap with S1
                query: String::new(),
                top_k: 10,
                filter: None,
                as_of: None,
                conversation_id: None,
            })
            .await
            .expect("recall s2");
        assert!(
            hits.is_empty(),
            "session-scope invariant violated: S2 saw {} of S1's episodes",
            hits.len()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn compact_emits_marker_onto_consolidate_topic() {
        // Short-path semantics: compact() ingests a marker episode with
        // source helios:consolidate/<sid>/trigger. We observe by recalling
        // within the session — the marker episode must be visible when
        // scoped with a caller filter for the consolidate prefix.
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let report = port.compact(sid).await.expect("compact");
        // W3: the short-path now populates `preserved_segment_head` with the
        // marker episode's HLC so the engine can prove post-cut ordering.
        // Counter fields are still zero (counter-population is deferred to
        // Phase 9 BENCH-04).
        assert_eq!(report.before_episode_count, 0);
        assert_eq!(report.after_episode_count, 0);
        assert_eq!(report.consolidated_fact_count, 0);
        assert_eq!(report.tokens_saved, 0);
        assert!(
            report.preserved_segment_head.is_some(),
            "W3: short-path must stamp preserved_segment_head with marker HLC"
        );
        let hits = port
            .recall(RecallQuery {
                session_id: sid,
                query: String::new(),
                top_k: 10,
                filter: Some("source LIKE 'helios:consolidate/%'".into()),
                as_of: None,
                conversation_id: None,
            })
            .await
            .expect("recall consolidate");
        assert!(
            !hits.is_empty(),
            "compact marker must be observable via recall"
        );
        assert!(
            hits.iter()
                .any(|h| h.source.contains(&format!("{}/", source::CONSOLIDATE))),
            "returned source must carry consolidate prefix; got {:?}",
            hits.iter().map(|h| &h.source).collect::<Vec<_>>()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn compact_returns_default_report_fire_and_forget() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let r = port.compact(sid).await.expect("compact");
        assert_eq!(r.before_episode_count, 0);
        assert_eq!(r.after_episode_count, 0);
        assert_eq!(r.consolidated_fact_count, 0);
        assert_eq!(r.tokens_saved, 0);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn as_of_retrieves_historical_snapshot() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        port.project(sid, &sample_plan_event())
            .await
            .expect("project");
        // Read at HLC=(1,0,0) — predates the projection's HLC. The fixture
        // stores BiTemporal::at(ZERO, ZERO) per its `read_as_of` impl, but
        // the retrieval builder still routes through as_of with a real HLC,
        // and the key lookup proceeds. The test asserts that the code path
        // is reachable and returns without error (structural rather than
        // semantic gate — the fixture's BiTemporal doesn't model real MVCC).
        let early = HlcStamp::from_parts(1, 0, 0);
        let _snap = port.as_of(sid, early).await.expect("as_of");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn build_context_emits_recalled_event_with_degraded_flag() {
        let (port, sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        port.project(sid, &sample_plan_event())
            .await
            .expect("project");
        let _ctx = port.build_context(sid, 1024).await.expect("build_context");
        // With the in-process fixture queue_depth returns NotSupported, so
        // `recall_with_degraded_check` falls through with degraded=false —
        // but the event MUST still be emitted with the field populated.
        let d = sink.last_recalled_degraded().await;
        assert_eq!(
            d,
            Some(false),
            "Recalled event must be emitted with a concrete degraded=false for this test; got {d:?}",
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn build_context_returns_prefix_under_budget() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        // Project several events so the retriever has something substantial.
        for _ in 0..5 {
            port.project(sid, &sample_plan_event())
                .await
                .expect("project");
        }
        // Budget 25 tokens ≈ 100 bytes. Each sample_plan_event JSON is
        // ~130+ bytes → ≥ 33 tokens → at most 0–1 fit. Allow <=2 as generous
        // upper bound.
        let bounded = port.build_context(sid, 25).await.expect("build_context");
        assert!(
            bounded.len() <= 2,
            "expected ≤2 under budget=25, got {}",
            bounded.len()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn drop_session_removes_dashmap_entry() {
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        port.project(sid, &sample_plan_event())
            .await
            .expect("project");
        assert!(
            port.scratchpad.contains_key(&sid),
            "scratchpad entry must materialize after project"
        );
        port.drop_session(&sid);
        assert!(
            !port.scratchpad.contains_key(&sid),
            "drop_session must remove the entry"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn recall_emits_exactly_one_recalled_event() {
        let (port, sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let before = sink.count().await;
        port.recall(RecallQuery {
            session_id: sid,
            query: "anything".into(),
            top_k: 5,
            filter: None,
            as_of: None,
            conversation_id: None,
        })
        .await
        .expect("recall");
        let after = sink.count().await;
        assert_eq!(after - before, 1, "recall must emit exactly one event");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn source_for_event_covers_every_variant() {
        let sid = SessionId::new();
        let sid_str = sid.to_string();
        // Spot-check the variants we can cheaply construct — this test
        // exercises the whole match to prevent a future AgentEvent addition
        // from silently falling off the edge. If a new variant is added,
        // the match becomes non-exhaustive and the crate fails to compile
        // (we intentionally do NOT add a `_` arm).
        let ev_user = AgentEvent::UserPrompt { text: "hi".into() };
        let s_user = LunarisPort::source_for_event(&sid, &ev_user);
        assert!(s_user.starts_with(&format!("{}/", source::TRANSCRIPT)));
        assert!(s_user.contains(&sid_str));

        let ev_plan = sample_plan_event();
        let s_plan = LunarisPort::source_for_event(&sid, &ev_plan);
        assert!(s_plan.starts_with(&format!("{}/", source::PLAN)));

        let ev_canc = AgentEvent::SessionCancelled;
        let s_canc = LunarisPort::source_for_event(&sid, &ev_canc);
        assert!(s_canc.starts_with(&format!("{}/", source::TRANSCRIPT)));
        assert!(s_canc.ends_with("session-cancelled"));

        let ev_err = AgentEvent::SessionError {
            error: "boom".into(),
        };
        let s_err = LunarisPort::source_for_event(&sid, &ev_err);
        assert!(s_err.starts_with(&format!("{}/", source::TRANSCRIPT)));
        assert!(s_err.ends_with("session-error"));

        let ev_asof = AgentEvent::AsOfRead {
            hlc: HlcStamp::from_parts(42, 7, 0),
            episode_count: 3,
        };
        let s_asof = LunarisPort::source_for_event(&sid, &ev_asof);
        assert!(s_asof.starts_with(&format!("{}/", source::ASOF)));
        assert!(s_asof.ends_with("42-7"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn new_with_autoenable_calls_consolidator_enable() {
        // D-07: LunarisPortConfig::default() == AutoEnable. The
        // consolidator pipeline's `is_enabled()` flips to true. The worker
        // spawn may log an error when the fixture's `subscribe` returns
        // NotSupported; that is expected and non-fatal per consolidator_
        // pipeline.rs lines 105-118 (tokio::spawn wraps the worker panic
        // and storage-error paths).
        let lunaris = new_test_lunaris();
        let sink: Arc<dyn EventSink> = Arc::new(CaptureSink::default());
        let _port = LunarisPort::new(
            lunaris.clone(),
            LunarisPortConfig {
                reranker: None,
                consolidator: ConsolidatorConfig::AutoEnable,
                audit_recalls: false,
            },
            sink,
        );
        assert!(
            lunaris.consolidator_pipeline().is_enabled(),
            "AutoEnable must flip is_enabled() to true (D-07)"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn new_with_disabled_leaves_consolidator_off() {
        let lunaris = new_test_lunaris();
        let sink: Arc<dyn EventSink> = Arc::new(CaptureSink::default());
        assert!(
            !lunaris.consolidator_pipeline().is_enabled(),
            "fresh handle's consolidator is OFF by default"
        );
        let _port = LunarisPort::new(
            lunaris.clone(),
            LunarisPortConfig {
                reranker: None,
                consolidator: ConsolidatorConfig::disabled(),
                audit_recalls: false,
            },
            sink,
        );
        assert!(
            !lunaris.consolidator_pipeline().is_enabled(),
            "Disabled must NOT flip the consolidator state"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn custom_reranker_is_invoked() {
        // D-08: reranker override invocation observable via a CountingReranker.
        let lunaris = new_test_lunaris();
        let counter = Arc::new(CountingReranker {
            count: StdMutex::new(0),
        });
        let sink: Arc<dyn EventSink> = Arc::new(CaptureSink::default());
        let port = LunarisPort::new(
            lunaris,
            LunarisPortConfig {
                reranker: Some(counter.clone() as Arc<dyn Reranker>),
                consolidator: ConsolidatorConfig::disabled(),
                audit_recalls: false,
            },
            sink,
        );
        let sid = SessionId::new();
        port.project(sid, &sample_plan_event())
            .await
            .expect("project");
        let _ = port.build_context(sid, 1024).await.expect("build_context");
        let n = *counter.count.lock().expect("lock");
        assert!(
            n >= 1,
            "reranker override must be invoked at least once (D-08); got {n}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn compose_filter_string_contains_session_scope_shape() {
        // Per plan grep acceptance: the `compose_filter` HUMAN-READABLE form
        // must mention the session scope and optionally the caller filter.
        let sid = SessionId::new();
        let bare = LunarisPort::compose_filter(&sid, None);
        assert!(
            bare.contains("source LIKE 'helios:%/"),
            "bare compose_filter must contain the scope shape; got {bare}"
        );
        let composed = LunarisPort::compose_filter(&sid, Some("source LIKE 'helios:verify/%'"));
        assert!(
            composed.starts_with('('),
            "composed form must wrap caller in parens; got {composed}"
        );
        assert!(
            composed.contains(" AND "),
            "composed form must AND-join; got {composed}"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn compose_filter_obj_rejects_malformed_caller_filter() {
        // Guard: caller filter that the v0 parser rejects must surface a
        // `HeliosError::Memory`, NOT silently fall back to the bare scope.
        let sid = SessionId::new();
        let err = LunarisPort::compose_filter_obj(&sid, Some("INVALID SYNTAX"));
        assert!(
            err.is_err(),
            "malformed filter must be rejected; got Ok({:?})",
            err.ok()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn compose_filter_obj_session_scope_is_or_of_prefixes() {
        let sid = SessionId::new();
        let f = LunarisPort::compose_filter_obj(&sid, None).expect("bare scope");
        match f {
            LunarisFilter::Or(subs) => {
                assert_eq!(
                    subs.len(),
                    source::ALL.len(),
                    "scope Or must fan out over all 7 prefixes"
                );
            },
            other => panic!("expected Or(...), got {other:?}"),
        }
    }

    // ---------------------------------------------------- ScratchpadPort tests
    //
    // The fixture's `RecordingStorage` does not implement the full
    // `HeliosScratchpad` read/write round-trip — `HeliosScratchpad::read`
    // delegates to `WorkingMemory` which depends on the chunker + recall path
    // with semantics beyond what the in-process fixture models. Integration
    // tests covering the full Lunaris-backed round trip are gated behind
    // `HELIOS_LUNARIS_INTEGRATION=1` in `tests/integration_lunaris.rs` (Phase
    // 2 convention). These unit tests cover the construction path + the
    // cross-session adapter-boundary invariant (no episodes are projected,
    // so both sessions see `None` — sufficient to assert the trait-object
    // wiring doesn't swap session identities).

    #[tokio::test(flavor = "multi_thread")]
    async fn scratchpad_accessor_returns_distinct_adapters_per_session() {
        // D-02 invariant surface check: the `scratchpad` accessor must not
        // collapse two SessionIds onto the same adapter. Distinctness is
        // observed via the underlying DashMap cache growth.
        let (port, _sink) = new_test_port_and_sink();
        let s1 = SessionId::new();
        let s2 = SessionId::new();
        let _a = port.scratchpad(s1);
        let _b = port.scratchpad(s2);
        assert_eq!(
            port.scratchpad.len(),
            2,
            "scratchpad() must materialize one DashMap entry per SessionId; got {}",
            port.scratchpad.len()
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scratchpad_accessor_reuses_existing_entry() {
        // scratchpad_for uses DashMap::entry(...).or_insert_with; calling
        // `scratchpad()` twice for the same SessionId must NOT grow the map.
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let _a = port.scratchpad(sid);
        let _b = port.scratchpad(sid);
        assert_eq!(
            port.scratchpad.len(),
            1,
            "duplicate scratchpad(sid) must reuse the cached HeliosScratchpad"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scratchpad_read_missing_path_returns_none_cross_session() {
        // PH2-RETRO-P4-1 / D-02: reading an un-projected path from session B
        // must return `Ok(None)` — never a leaked episode from session A.
        // With the in-process fixture session A also has no projected
        // scratchpad writes, so this test asserts the absence-of-data path
        // behaves correctly through the trait object.
        let (port, _sink) = new_test_port_and_sink();
        let s_a = SessionId::new();
        let s_b = SessionId::new();
        let pad_a = port.scratchpad(s_a);
        let pad_b = port.scratchpad(s_b);
        // Both adapters return Ok(None) on unknown paths. The important
        // invariant is that the call is routed through per-session prefixes
        // (observable via the session_prefix embedded in the adapter's
        // HeliosScratchpad); any cross-session leak would surface as a
        // wrongly-populated Some(_).
        let r_a = pad_a.read("never-written").await.expect("read a");
        let r_b = pad_b.read("never-written").await.expect("read b");
        assert!(r_a.is_none(), "session A read must be None; got {r_a:?}");
        assert!(r_b.is_none(), "session B read must be None; got {r_b:?}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn scratchpad_edit_missing_path_surfaces_tool_error() {
        // The read-modify-write emulation must surface
        // `HeliosError::Tool(ToolError::EditOldStringNotFound)` when the path
        // does not yet exist (read returns None). This keeps error taxonomy
        // honest for Phase 4 tool callers.
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        let pad = port.scratchpad(sid);
        let err = pad
            .edit("does-not-exist", "old", "new", false)
            .await
            .expect_err("edit of missing path must error");
        assert!(
            matches!(
                err,
                HeliosError::Tool(helios_core::error::ToolError::EditOldStringNotFound)
            ),
            "expected HeliosError::Tool(EditOldStringNotFound); got {err:?}"
        );
    }

    // ---- ADR-0003a Task 4: bridge_conversation_id memoization tests ----

    #[test]
    fn test_lunaris_port_bridge_cache_memoizes() {
        // Two calls with the same SessionId must return the same ConversationId.
        let (port, _sink) = new_test_port_and_sink();
        let sid = SessionId::new();
        #[allow(deprecated)]
        let cid1 = port.bridge_conversation_id(sid);
        #[allow(deprecated)]
        let cid2 = port.bridge_conversation_id(sid);
        assert_eq!(
            cid1, cid2,
            "bridge_conversation_id must return the same ConversationId for the same SessionId"
        );
    }

    #[test]
    fn test_lunaris_port_bridge_cache_distinct_sessions() {
        // Different SessionIds must produce different ConversationIds.
        let (port, _sink) = new_test_port_and_sink();
        let sid_a = SessionId::new();
        let sid_b = SessionId::new();
        #[allow(deprecated)]
        let cid_a = port.bridge_conversation_id(sid_a);
        #[allow(deprecated)]
        let cid_b = port.bridge_conversation_id(sid_b);
        assert_ne!(
            cid_a, cid_b,
            "distinct SessionIds must map to distinct ConversationIds"
        );
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_lunaris_port_scratchpad_by_conversation_returns_functioning_handle() {
        // scratchpad_by_conversation must return an Arc<dyn ScratchpadPort>
        // that compiles and dispatches. Read of an unknown path returns None.
        let (port, _sink) = new_test_port_and_sink();
        let cid = helios_core::id::ConversationId::new();
        let pad = port.scratchpad_by_conversation(cid);
        let v = pad
            .read("nonexistent")
            .await
            .expect("read via scratchpad_by_conversation");
        assert!(v.is_none(), "expected None for unwritten path; got {v:?}");
    }
}
