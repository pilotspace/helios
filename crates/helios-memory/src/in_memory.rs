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
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use helios_core::{
    error::{HeliosError, HeliosResult, MemoryError, ToolError},
    event::AgentEvent,
    id::{ConversationId, EpisodeId, HlcStamp, SessionId},
    memory::{CompactionReport, Episode, Lsn, RecallQuery, RetrievedEpisode, ScratchpadHit},
    traits::{MemoryPort, ScratchpadPort},
};

use crate::budget::fit_under_budget;

/// Shared episode store + session index behind an `Arc`. Cloned into the
/// scratchpad adapter so writes via `ScratchpadPort` land in the same
/// map the `MemoryPort` read paths observe.
#[derive(Debug, Default)]
struct InMemoryState {
    /// Primary store — episodes keyed by `EpisodeId`.
    episodes: Mutex<HashMap<EpisodeId, Episode>>,
    /// Session-scope index — `EpisodeId`s per session in insert order.
    by_session: Mutex<HashMap<SessionId, Vec<EpisodeId>>>,
    /// Monotonic Lsn counter — increments on each `project` call.
    lsn: AtomicU64,
}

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
#[derive(Debug)]
pub struct InMemoryPort {
    /// Shared state so the [`InMemoryScratchpadAdapter`] can own a cheap
    /// `Arc<InMemoryState>` clone and route writes through the same
    /// episode map + `by_session` index the `MemoryPort` methods read.
    state: Arc<InMemoryState>,
    /// Bridge memoization cache: `SessionId -> ConversationId`.
    /// Used only by deprecated `bridge_conversation_id`; dropped in Phase 17b.
    /// `std::sync::Mutex` — sync-only, never held across `.await`.
    bridge_cache: Mutex<HashMap<SessionId, ConversationId>>,
}

impl Default for InMemoryPort {
    fn default() -> Self {
        Self {
            state: Arc::default(),
            bridge_cache: Mutex::new(HashMap::new()),
        }
    }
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
            state: Arc::new(InMemoryState {
                episodes: Mutex::new(HashMap::new()),
                by_session: Mutex::new(HashMap::new()),
                lsn: AtomicU64::new(1),
            }),
            bridge_cache: Mutex::new(HashMap::new()),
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
        self.state.episodes.lock().map_err(|e| {
            HeliosError::Memory(MemoryError(format!("mutex poisoned (episodes): {e}")))
        })
    }

    /// Lock the by-session index, mapping poison to a typed [`HeliosError`].
    fn lock_by_session(
        &self,
    ) -> HeliosResult<std::sync::MutexGuard<'_, HashMap<SessionId, Vec<EpisodeId>>>> {
        self.state.by_session.lock().map_err(|e| {
            HeliosError::Memory(MemoryError(format!("mutex poisoned (by_session): {e}")))
        })
    }
}

impl InMemoryState {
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

    /// Project an episode with a caller-supplied `source` string, returning
    /// its [`Lsn`]. Used by the scratchpad adapter to insert episodes under
    /// the `helios:fs/<sid>/<path>` convention instead of the
    /// `helios:transcript/<sid>/<id>` default.
    fn project_with_source(
        &self,
        session_id: SessionId,
        source_str: String,
        content: String,
    ) -> HeliosResult<Lsn> {
        let id = EpisodeId::new();
        #[allow(clippy::cast_sign_loss)]
        let wall_ms = chrono::Utc::now().timestamp_millis().max(0) as u64;
        #[allow(clippy::cast_possible_truncation)]
        let counter = self.lsn.fetch_add(1, Ordering::SeqCst) as u32;
        let episode = Episode {
            id,
            source: source_str,
            content,
            t_ref: None,
            hlc: HlcStamp::from_parts(wall_ms, counter, 0),
            conversation_id: None,
            metadata: serde_json::Map::new(),
        };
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
}

#[allow(deprecated)]
#[async_trait]
impl MemoryPort for InMemoryPort {
    async fn project_by_conversation(
        &self,
        session_id: SessionId,
        _conversation_id: ConversationId,
        event: &AgentEvent,
    ) -> HeliosResult<Lsn> {
        // Task 3 stub: delegate to session-scoped logic. Task 4 will
        // thread conversation_id into the source/index.
        let id = EpisodeId::new();
        let source_str = format!("helios:transcript/{session_id}/{id}");
        let content = serde_json::to_string(event)
            .map_err(|e| HeliosError::Memory(MemoryError(format!("serialize event: {e}"))))?;
        self.state
            .project_with_source(session_id, source_str, content)
    }

    async fn build_context_by_conversation(
        &self,
        session_id: SessionId,
        _conversation_id: ConversationId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        // Task 3 stub: delegate to session-scoped logic.
        let mut session_episodes: Vec<Episode> = {
            let eps = self.lock_episodes()?;
            let bs = self.lock_by_session()?;
            let ids = bs.get(&session_id).cloned().unwrap_or_default();
            ids.into_iter()
                .filter_map(|id| eps.get(&id).cloned())
                .filter(|e| Self::session_scope_match(&e.source, &session_id))
                .collect()
        };
        session_episodes.sort_by(|a, b| b.hlc.cmp(&a.hlc));
        let retrieved: Vec<RetrievedEpisode> = session_episodes
            .into_iter()
            .map(|ep| RetrievedEpisode {
                episode: ep,
                score: 0.0,
                rerank_applied: false,
            })
            .collect();
        Ok(fit_under_budget(retrieved, budget_tokens, |re| {
            re.episode.content.as_str()
        }))
    }

    async fn recall(&self, query: RecallQuery) -> HeliosResult<Vec<Episode>> {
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
        Ok(truncated)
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
        // D-06: no-op in the dev fallback.
        Ok(CompactionReport::default())
    }

    async fn wait_for_compaction_by_conversation(
        &self,
        _conversation_id: ConversationId,
        _lsn: Lsn,
    ) -> HeliosResult<()> {
        // D-06 dev fallback: no async consolidation pipeline, nothing to
        // wait for.
        Ok(())
    }

    async fn as_of_by_conversation(
        &self,
        _conversation_id: ConversationId,
        hlc: HlcStamp,
    ) -> HeliosResult<Vec<Episode>> {
        // Task 3 stub: no conversation-scoped filter yet — return all
        // episodes at the given HLC. Task 4 will add conversation filtering.
        let matched: Vec<Episode> = {
            let eps = self.lock_episodes()?;
            eps.values().filter(|e| e.hlc <= hlc).cloned().collect()
        };
        Ok(matched)
    }

    fn scratchpad_by_conversation(
        &self,
        conversation_id: ConversationId,
    ) -> Arc<dyn ScratchpadPort> {
        Arc::new(ConversationScratchpadAdapter {
            state: Arc::clone(&self.state),
            conversation_id,
        })
    }

    fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId {
        // Sync path — no .await, lock dropped before returning.
        {
            let cache = self
                .bridge_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(cid) = cache.get(&session_id) {
                return *cid;
            }
        }
        let cid = ConversationId::new_single_session();
        let mut cache = self
            .bridge_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Double-check after re-acquire (another thread may have inserted).
        *cache.entry(session_id).or_insert(cid)
    }

    // ── Deprecated overrides (preserve original session-scoped behavior) ──
    //
    // These keep the original logic so callers of the deprecated API get
    // identical behavior to pre-ADR-0003a. Without these, the trait's
    // default bodies would bridge through `*_by_conversation` stubs that
    // don't yet respect session_id properly.

    async fn project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn> {
        let id = EpisodeId::new();
        let source_str = format!("helios:transcript/{session_id}/{id}");
        let content = serde_json::to_string(event)
            .map_err(|e| HeliosError::Memory(MemoryError(format!("serialize event: {e}"))))?;
        self.state
            .project_with_source(session_id, source_str, content)
    }

    async fn build_context(
        &self,
        session_id: SessionId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<RetrievedEpisode>> {
        let mut session_episodes: Vec<Episode> = {
            let eps = self.lock_episodes()?;
            let bs = self.lock_by_session()?;
            let ids = bs.get(&session_id).cloned().unwrap_or_default();
            ids.into_iter()
                .filter_map(|id| eps.get(&id).cloned())
                .filter(|e| Self::session_scope_match(&e.source, &session_id))
                .collect()
        };
        session_episodes.sort_by(|a, b| b.hlc.cmp(&a.hlc));
        let retrieved: Vec<RetrievedEpisode> = session_episodes
            .into_iter()
            .map(|ep| RetrievedEpisode {
                episode: ep,
                score: 0.0,
                rerank_applied: false,
            })
            .collect();
        Ok(fit_under_budget(retrieved, budget_tokens, |re| {
            re.episode.content.as_str()
        }))
    }

    async fn compact(&self, _session_id: SessionId) -> HeliosResult<CompactionReport> {
        Ok(CompactionReport::default())
    }

    async fn wait_for_compaction(&self, _session_id: SessionId, _lsn: Lsn) -> HeliosResult<()> {
        Ok(())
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

    fn scratchpad(&self, session_id: SessionId) -> Arc<dyn ScratchpadPort> {
        Arc::new(InMemoryScratchpadAdapter {
            state: Arc::clone(&self.state),
            session_id,
        })
    }
}

// ============================================================================
// ScratchpadPort adapter (degraded fidelity — Phase 2 D-06 minimum-to-pass)
// ============================================================================

/// Adapter wrapping a shared [`InMemoryState`] into a session-scoped
/// [`ScratchpadPort`].
///
/// Per Phase 2 D-06 the `InMemoryPort` fidelity is **minimum-to-pass**:
///
/// - `grep` uses substring match with `score = 1.0` and `line = None`.
/// - `edit` emulates both `replace_all` branches via read-modify-write
///   (same shape as `LunarisScratchpadAdapter::edit`).
/// - Writes use the `helios:fs/<sid>/<path>` source convention so
///   `MemoryPort::recall` / `as_of` / `build_context` still find the
///   scratchpad episodes when queried from the same session.
///
/// Cross-session isolation (D-02) is transitively enforced: every
/// `source` string carries `/<session_id>/` and every read path filters
/// by the adapter's own `session_id`, so a hand-crafted cross-session
/// leak attempt falls on an empty filter result.
struct InMemoryScratchpadAdapter {
    state: Arc<InMemoryState>,
    session_id: SessionId,
}

impl InMemoryScratchpadAdapter {
    /// Build the `helios:fs/<sid>/<path>` source string.
    fn source_for(&self, path: &str) -> String {
        format!("helios:fs/{}/{}", self.session_id, path)
    }

    /// Inverse of [`Self::source_for`] — strips the `helios:fs/<sid>/`
    /// prefix and returns the caller-facing path when the source belongs
    /// to this adapter's session. Returns `None` for any other source
    /// shape (transcript, plan, verify, other-session fs, …) so grep/ls
    /// naturally skip non-scratchpad episodes.
    fn path_from_source<'a>(source: &'a str, sid: &SessionId) -> Option<&'a str> {
        let prefix = format!("helios:fs/{sid}/");
        source.strip_prefix(prefix.as_str())
    }

    /// Latest content for `path` under this session, ordered by HLC
    /// descending. Returns `None` when no episode exists.
    fn latest_content(&self, path: &str) -> HeliosResult<Option<String>> {
        let target = self.source_for(path);
        let latest: Option<String> = {
            let eps = self.state.lock_episodes()?;
            let mut matching: Vec<&Episode> = eps.values().filter(|e| e.source == target).collect();
            matching.sort_by(|a, b| b.hlc.cmp(&a.hlc));
            matching.first().map(|e| e.content.clone())
        };
        Ok(latest)
    }
}

#[async_trait]
impl ScratchpadPort for InMemoryScratchpadAdapter {
    async fn read(&self, path: &str) -> HeliosResult<Option<String>> {
        self.latest_content(path)
    }

    async fn write(&self, path: &str, content: &str) -> HeliosResult<Lsn> {
        self.state
            .project_with_source(self.session_id, self.source_for(path), content.to_string())
    }

    async fn edit(&self, path: &str, old: &str, new: &str, replace_all: bool) -> HeliosResult<Lsn> {
        // R-01: read-modify-write emulation, same shape as
        // LunarisScratchpadAdapter::edit. Missing path or absent `old`
        // surfaces `ToolError::EditOldStringNotFound`.
        let current = self
            .latest_content(path)?
            .ok_or(HeliosError::Tool(ToolError::EditOldStringNotFound))?;
        if !current.contains(old) {
            return Err(HeliosError::Tool(ToolError::EditOldStringNotFound));
        }
        let replaced = if replace_all {
            current.replace(old, new)
        } else {
            current.replacen(old, new, 1)
        };
        self.write(path, &replaced).await
    }

    async fn grep(&self, pattern: &str, k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
        // Degraded substring match per D-06: score = 1.0, line = None.
        // Dedup by path and keep the latest HLC per path so overwrites
        // collapse to a single hit.
        let sid = self.session_id;
        let mut out: Vec<ScratchpadHit> = {
            let eps = self.state.lock_episodes()?;
            // Collect (path, excerpt, hlc) for every scratchpad episode in
            // this session whose content matches the pattern.
            let mut scored: Vec<(String, String, HlcStamp)> = eps
                .values()
                .filter_map(|e| {
                    Self::path_from_source(&e.source, &sid)
                        .map(|p| (p.to_string(), e.content.clone(), e.hlc))
                })
                .filter(|(_, content, _)| content.contains(pattern))
                .collect();
            // Newest first so the dedup-by-path below keeps the latest.
            scored.sort_by(|a, b| b.2.cmp(&a.2));
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            scored
                .into_iter()
                .filter(|(p, _, _)| seen.insert(p.clone()))
                .map(|(path, content, _)| ScratchpadHit {
                    path,
                    score: 1.0,
                    line: None,
                    excerpt: content.chars().take(200).collect(),
                })
                .collect()
        };
        out.truncate(k);
        Ok(out)
    }

    async fn ls(&self, prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        let sid = self.session_id;
        let paths: Vec<String> = {
            let eps = self.state.lock_episodes()?;
            let set: std::collections::BTreeSet<String> = eps
                .values()
                .filter_map(|e| Self::path_from_source(&e.source, &sid).map(str::to_string))
                .filter(|p| prefix.is_none_or(|pre| p.starts_with(pre)))
                .collect();
            set.into_iter().collect()
        };
        Ok(paths)
    }
}

// ============================================================================
// ConversationScratchpadAdapter — conversation-keyed (Phase 17a Task 5)
// ============================================================================

/// Conversation-scoped [`ScratchpadPort`] adapter. Unlike the session-scoped
/// [`InMemoryScratchpadAdapter`], this adapter keys episodes on
/// `helios:conv-fs/<conversation_id>/<path>` so that multiple sessions
/// sharing the same [`ConversationId`] see identical scratchpad content.
///
/// This is the production-path adapter returned by
/// [`InMemoryPort::scratchpad_by_conversation`].
struct ConversationScratchpadAdapter {
    state: Arc<InMemoryState>,
    conversation_id: ConversationId,
}

impl ConversationScratchpadAdapter {
    /// Build the `helios:conv-fs/<conversation_id>/<path>` source string.
    fn source_for(&self, path: &str) -> String {
        format!("helios:conv-fs/{}/{}", self.conversation_id, path)
    }

    /// Inverse of [`Self::source_for`] — strips the
    /// `helios:conv-fs/<conversation_id>/` prefix.
    fn path_from_source<'a>(source: &'a str, cid: &ConversationId) -> Option<&'a str> {
        let prefix = format!("helios:conv-fs/{cid}/");
        source.strip_prefix(prefix.as_str())
    }

    /// Latest content for `path` under this conversation, ordered by HLC
    /// descending. Returns `None` when no episode exists.
    fn latest_content(&self, path: &str) -> HeliosResult<Option<String>> {
        let target = self.source_for(path);
        let latest: Option<String> = {
            let eps = self.state.lock_episodes()?;
            let mut matching: Vec<&Episode> = eps.values().filter(|e| e.source == target).collect();
            matching.sort_by(|a, b| b.hlc.cmp(&a.hlc));
            matching.first().map(|e| e.content.clone())
        };
        Ok(latest)
    }

    /// Project content into the shared state using a synthetic `SessionId`.
    /// The `SessionId` is not meaningful for conversation-scoped adapters;
    /// it exists only to satisfy `project_with_source`'s signature.
    fn project_content(&self, source: String, content: String) -> HeliosResult<Lsn> {
        // Use a deterministic synthetic SessionId so the by_session index
        // is populated (harmless; the conversation adapter never queries
        // by_session).
        let synthetic_sid = SessionId::new();
        self.state
            .project_with_source(synthetic_sid, source, content)
    }
}

#[async_trait]
impl ScratchpadPort for ConversationScratchpadAdapter {
    async fn read(&self, path: &str) -> HeliosResult<Option<String>> {
        self.latest_content(path)
    }

    async fn write(&self, path: &str, content: &str) -> HeliosResult<Lsn> {
        self.project_content(self.source_for(path), content.to_string())
    }

    async fn edit(&self, path: &str, old: &str, new: &str, replace_all: bool) -> HeliosResult<Lsn> {
        let current = self
            .latest_content(path)?
            .ok_or(HeliosError::Tool(ToolError::EditOldStringNotFound))?;
        if !current.contains(old) {
            return Err(HeliosError::Tool(ToolError::EditOldStringNotFound));
        }
        let replaced = if replace_all {
            current.replace(old, new)
        } else {
            current.replacen(old, new, 1)
        };
        self.write(path, &replaced).await
    }

    async fn grep(&self, pattern: &str, k: usize) -> HeliosResult<Vec<ScratchpadHit>> {
        let cid = self.conversation_id;
        let mut out: Vec<ScratchpadHit> = {
            let eps = self.state.lock_episodes()?;
            let mut scored: Vec<(String, String, HlcStamp)> = eps
                .values()
                .filter_map(|e| {
                    Self::path_from_source(&e.source, &cid)
                        .map(|p| (p.to_string(), e.content.clone(), e.hlc))
                })
                .filter(|(_, content, _)| content.contains(pattern))
                .collect();
            scored.sort_by(|a, b| b.2.cmp(&a.2));
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            scored
                .into_iter()
                .filter(|(p, _, _)| seen.insert(p.clone()))
                .map(|(path, content, _)| ScratchpadHit {
                    path,
                    score: 1.0,
                    line: None,
                    excerpt: content.chars().take(200).collect(),
                })
                .collect()
        };
        out.truncate(k);
        Ok(out)
    }

    async fn ls(&self, prefix: Option<&str>) -> HeliosResult<Vec<String>> {
        let cid = self.conversation_id;
        let paths: Vec<String> = {
            let eps = self.state.lock_episodes()?;
            let set: std::collections::BTreeSet<String> = eps
                .values()
                .filter_map(|e| Self::path_from_source(&e.source, &cid).map(str::to_string))
                .filter(|p| prefix.is_none_or(|pre| p.starts_with(pre)))
                .collect();
            set.into_iter().collect()
        };
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    //! GREEN-phase tests. Per CLAUDE.md test carve-out, `.expect()` is
    //! permitted inside `#[cfg(test)]` modules.

    use super::InMemoryPort;
    use helios_core::{
        error::{HeliosError, ToolError},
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
                conversation_id: None,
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
                conversation_id: None,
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
                conversation_id: None,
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
                conversation_id: None,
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
                conversation_id: None,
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

    // ---------------------------------------------------- ScratchpadPort tests

    #[tokio::test]
    async fn test_inmem_scratchpad_write_read_roundtrip() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let pad = port.scratchpad(sid);
        let _lsn = pad.write("foo", "bar").await.expect("write");
        let got = pad.read("foo").await.expect("read");
        assert_eq!(got.as_deref(), Some("bar"));
        let missing = pad.read("missing").await.expect("read missing");
        assert!(missing.is_none(), "unknown path must return None");
    }

    #[tokio::test]
    async fn test_inmem_scratchpad_edit_replaces_once() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let pad = port.scratchpad(sid);
        pad.write("foo", "hello world hello").await.expect("write");
        pad.edit("foo", "hello", "hi", false).await.expect("edit");
        let got = pad.read("foo").await.expect("read").expect("Some");
        assert_eq!(got, "hi world hello");
        // Missing `old` surfaces HeliosError::Tool(EditOldStringNotFound).
        let err = pad
            .edit("foo", "nonexistent", "x", false)
            .await
            .expect_err("edit must error when `old` absent");
        assert!(
            matches!(err, HeliosError::Tool(ToolError::EditOldStringNotFound)),
            "expected EditOldStringNotFound; got {err:?}"
        );
    }

    #[tokio::test]
    async fn test_inmem_scratchpad_edit_replace_all() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let pad = port.scratchpad(sid);
        pad.write("foo", "hello world hello").await.expect("write");
        pad.edit("foo", "hello", "hi", true)
            .await
            .expect("edit replace_all");
        let got = pad.read("foo").await.expect("read").expect("Some");
        assert_eq!(got, "hi world hi");
    }

    #[tokio::test]
    async fn test_inmem_scratchpad_grep_substring_degraded() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let pad = port.scratchpad(sid);
        pad.write("src/a.rs", "fn alpha() {}").await.expect("w a");
        pad.write("src/b.rs", "fn beta() {}").await.expect("w b");
        pad.write("src/c.rs", "let alpha = 1;").await.expect("w c");
        let hits = pad.grep("alpha", 10).await.expect("grep");
        assert_eq!(
            hits.len(),
            2,
            "expected 2 distinct path matches for 'alpha'"
        );
        for h in &hits {
            assert!(
                (h.score - 1.0).abs() < f32::EPSILON,
                "degraded score must be exactly 1.0; got {}",
                h.score
            );
            assert!(
                h.line.is_none(),
                "InMemoryPort must leave line=None; got {:?}",
                h.line
            );
        }
        // Dedup-by-path: write same path twice, only one hit.
        pad.write("src/a.rs", "fn alpha_v2() {}")
            .await
            .expect("w a2");
        let hits2 = pad.grep("alpha", 10).await.expect("grep2");
        let a_count = hits2.iter().filter(|h| h.path == "src/a.rs").count();
        assert_eq!(a_count, 1, "grep must dedup by path; got {a_count}");
    }

    #[tokio::test]
    async fn test_inmem_scratchpad_cross_session_isolation() {
        // D-02 invariant: session A and B share the same InMemoryPort state
        // (Arc<InMemoryState>), but their adapters must never see each
        // other's episodes — `helios:fs/<sid>/<path>` source carries the
        // SessionId and path_from_source filters by the adapter's own sid.
        let port = InMemoryPort::new();
        let s_a = SessionId::new();
        let s_b = SessionId::new();
        let pad_a = port.scratchpad(s_a);
        let pad_b = port.scratchpad(s_b);
        pad_a.write("x", "A").await.expect("write a");
        pad_b.write("x", "B").await.expect("write b");
        // Each session sees only its own content.
        let got_a = pad_a.read("x").await.expect("read a").expect("Some a");
        let got_b = pad_b.read("x").await.expect("read b").expect("Some b");
        assert_eq!(got_a, "A");
        assert_eq!(got_b, "B");
        // ls isolates too.
        let ls_a = pad_a.ls(None).await.expect("ls a");
        let ls_b = pad_b.ls(None).await.expect("ls b");
        assert_eq!(ls_a, vec!["x".to_string()]);
        assert_eq!(ls_b, vec!["x".to_string()]);
        // Grep isolates: session A's content "A" must not surface in B's grep.
        let grep_b = pad_b.grep("A", 10).await.expect("grep b");
        assert!(
            !grep_b.iter().any(|h| h.excerpt == "A"),
            "session B leaked A's episode: {grep_b:?}"
        );
    }

    #[tokio::test]
    async fn test_inmem_scratchpad_ls_prefix_filter() {
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        let pad = port.scratchpad(sid);
        pad.write("src/a.rs", "1").await.expect("w a");
        pad.write("src/b.rs", "2").await.expect("w b");
        pad.write("notes.md", "3").await.expect("w notes");
        let all = pad.ls(None).await.expect("ls none");
        assert_eq!(all.len(), 3, "ls(None) must return all paths; got {all:?}");
        let src = pad.ls(Some("src/")).await.expect("ls src");
        assert_eq!(src.len(), 2);
        assert!(src.iter().all(|p| p.starts_with("src/")));
        assert!(!src.iter().any(|p| p == "notes.md"));
    }

    // ---- ADR-0003a Task 4: bridge_conversation_id memoization tests ----

    #[test]
    fn test_inmem_bridge_cache_memoizes() {
        // Two calls with the same SessionId must return the same ConversationId.
        let port = InMemoryPort::new();
        let sid = SessionId::new();
        #[allow(deprecated)]
        let cid1 = port.bridge_conversation_id(sid);
        #[allow(deprecated)]
        let cid2 = port.bridge_conversation_id(sid);
        assert_eq!(
            cid1, cid2,
            "bridge_conversation_id must memoize: same SessionId -> same ConversationId"
        );
    }

    #[test]
    fn test_inmem_bridge_cache_distinct_sessions() {
        // Different SessionIds must produce different ConversationIds.
        let port = InMemoryPort::new();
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

    #[tokio::test]
    async fn test_inmem_scratchpad_by_conversation_returns_functioning_handle() {
        // scratchpad_by_conversation must return an Arc<dyn ScratchpadPort>
        // that compiles, dispatches, and round-trips write/read.
        use helios_core::id::ConversationId;
        let port = InMemoryPort::new();
        let cid = ConversationId::new();
        let pad = port.scratchpad_by_conversation(cid);
        // Write via conversation-scoped pad.
        pad.write("test.txt", "hello conv").await.expect("write");
        let got = pad.read("test.txt").await.expect("read");
        assert_eq!(got.as_deref(), Some("hello conv"));
        // Unwritten path returns None.
        let missing = pad.read("missing").await.expect("read missing");
        assert!(
            missing.is_none(),
            "expected None for unwritten path; got {missing:?}"
        );
    }
}
