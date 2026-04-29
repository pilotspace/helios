# Phase 17b: Recipes 2-5 + Compaction + Drop Bridges [v1.0-beta]

**Status:** PLANNED
**Milestone:** v1.0 Helios Studio (beta)
**Requirements:** REC-01..REC-10, CONV-03, CONV-04
**Depends on:** Phase 17a (bridges + ConversationId), Phase 14a (ArtifactStore for ArtifactHistory)
**Sources:** blueprint §7 (Memory System — recipes 1-5), §16 (compaction); ADR-0003a (bridge cleanup)

---

## 1. Overview

Four deliverables in strict sequence:

1. **Bridge-drop** (atomic per-crate, topo-sorted) — remove all `#[deprecated]` from 17a
2. **4 new recipes** in `helios-memory::recipes` (EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge)
3. **3 compaction policies** (Conversation, Long-running Act, Subagent)
4. **Citation chips** in the frontend (scratchpad, episode, artifact)

### Execution order

```
Task 1: Bridge-drop (must land first — cleans the workspace)
Task 2: EpisodicLog recipe
Task 3: ConversationDigest recipe + Conversation compaction policy  } parallel after T2
Task 4: ArtifactHistory recipe                                       }
Task 5: ProjectKnowledge recipe
Task 6: Long-running Act + Subagent compaction policies
Task 7: Citation chips frontend (scratchpad:line, ep:HLC, artifact:hunk)
Task 8: Performance gates + /compact + /unpack commands
```

---

## 2. Bridge-Drop Strategy (Task 1)

Per ADR-0003a: atomic per-crate in topo-sort order so CI stays green at each commit.

**Topo-sort order:**
1. `helios-core` — remove deprecated trait default-body methods + bridge_conversation_id
2. `helios-memory` — remove `#![allow(deprecated)]`, update LunarisPort + InMemoryPort
3. `helios-engine` — remove `#![allow(deprecated)]`, rewrite all callers to `*_by_conversation`
4. `helios-tools` — same
5. `helios-eval` — same
6. `helios-cli` + `helios-tui` — same
7. `studio/src-tauri` — same

**Verification gate:** `cargo clippy --workspace -- -D deprecated` must return zero warnings after all 7 commits. `grep -rn "bridge_conversation_id\|#\[deprecated\]" crates/ studio/` must return zero hits.

**Commit pattern:** one commit per crate, message: `refactor(<crate>): drop deprecated SessionId-keyed MemoryPort bridges (17b)`

---

## 3. Recipe Designs

### EpisodicLog (REC-01)

```rust
// helios-memory/src/recipes/episodic_log.rs
pub struct EpisodicLogRecipe;

impl EpisodicLogRecipe {
    /// Auto-written from event bus on every EngineEvent.
    pub async fn record(&self, port: &dyn MemoryPort, episode: Episode) -> HeliosResult<Lsn>;
    
    /// RRF hybrid recall: BM25 keyword + semantic vector ranking.
    pub async fn recall(
        &self,
        port: &dyn MemoryPort,
        conversation_id: ConversationId,
        query: &str,
        limit: usize,
    ) -> HeliosResult<Vec<Episode>>;
}
```

Schema fields: `{ session_id, conversation_id, hlc, episode_kind, payload, parent_id }`
Write trigger: every EngineEvent via PostToolUse hook + direct engine call.
Recall: `RecallQuery { conversation_id, keyword, limit }` → RRF merge of keyword + semantic scores.
Bounds: 1M episodes per project before compaction nudge.

### ConversationDigest (REC-02)

```rust
pub struct ConversationDigestRecipe;

impl ConversationDigestRecipe {
    /// Build a digest from a range of episodes (oldest 50% of conversation).
    pub async fn compact(
        &self,
        port: &dyn MemoryPort,
        conversation_id: ConversationId,
        range: (HlcStamp, HlcStamp),
    ) -> HeliosResult<Digest>;

    /// Restore from most recent digest (for /unpack command).
    pub async fn restore_latest(
        &self,
        port: &dyn MemoryPort,
        conversation_id: ConversationId,
    ) -> HeliosResult<Option<Digest>>;
}

pub struct Digest {
    pub conversation_id: ConversationId,
    pub range: (HlcStamp, HlcStamp),
    pub summary: String,
    pub key_decisions: Vec<String>,
    pub citations: Vec<EpisodeId>,  // provenance for /unpack
}
```

### ArtifactHistory (REC-03)

```rust
pub struct ArtifactHistoryRecipe;

impl ArtifactHistoryRecipe {
    /// Auto-written on every ArtifactCreated / ArtifactUpdated engine event.
    pub async fn record_version(
        &self,
        port: &dyn MemoryPort,
        artifact_id: ArtifactId,
        version_ref: VersionRef,  // from helios-vcs
        description: String,
        diff_stats: DiffStats,
    ) -> HeliosResult<()>;

    /// Semantic search over artifact history ("what changed in the pricing page").
    pub async fn search(
        &self,
        port: &dyn MemoryPort,
        artifact_id: ArtifactId,
        query: &str,
    ) -> HeliosResult<Vec<ArtifactVersionMeta>>;
}

pub struct ArtifactVersionMeta {
    pub artifact_id: ArtifactId,
    pub version_ref: VersionRef,
    pub hlc: HlcStamp,
    pub description: String,
    pub diff_stats: DiffStats,  // lines_added, lines_removed
}
```

### ProjectKnowledge (REC-04)

```rust
pub struct ProjectKnowledgeRecipe;

impl ProjectKnowledgeRecipe {
    /// Distilled fact (explicit /remember or Consolidator pipeline).
    pub async fn remember(
        &self,
        port: &dyn MemoryPort,
        project_id: ProjectId,
        fact: String,
        evidence_episodes: Vec<EpisodeId>,
        confidence: f32,
    ) -> HeliosResult<()>;

    /// Load all project facts for Plan-phase system-prompt prefix.
    pub async fn load_for_context(
        &self,
        port: &dyn MemoryPort,
        project_id: ProjectId,
        budget_tokens: u32,
    ) -> HeliosResult<Vec<KnowledgeFact>>;
}

pub struct KnowledgeFact {
    pub fact: String,
    pub confidence: f32,
    pub evidence_episodes: Vec<EpisodeId>,
    pub decay: f32,  // 0.0 = permanent, 1.0 = stale
}
```

---

## 4. Compaction Policies (REC-06..08)

### Conversation compaction (REC-06)

Trigger: context > 80% budget (tracked via `CostTracker::context_fraction()`).

```rust
pub async fn apply_conversation_compaction(
    port: &dyn MemoryPort,
    conversation_id: ConversationId,
    current_context: &[Episode],
    budget_tokens: u32,
) -> HeliosResult<CompactionResult> {
    // 1. Identify oldest 50% of turns
    // 2. Build ConversationDigest from that range
    // 3. Replace inline in context — digest takes the slot of the oldest turn
    // 4. Pinned set: scratchpad + last 5 turns + last VerifyReport + active artifact refs
    // 5. Return CompactionResult { removed_episodes, digest_id, tokens_freed }
}
```

### Long-running Act compaction (REC-07)

Trigger: Act phase context > 60%.
Strategy: rolling window — drop oldest non-pinned turns.
Pinned: scratchpad + current plan node + last VerifyReport + last 3 tool outputs.

### Subagent compaction (REC-08)

Strategy: fresh window on spawn. Parent passes `SubagentBrief`.
Subagent receives only its scoped recipes + brief. No parent chat history.
Subagent has its own scratchpad (separate ConversationId scoped to subagent).

---

## 5. Task Breakdown

### Task 1: Bridge-drop (7 atomic per-crate commits)

Files modified across workspace — see §2 for topo-sort.

**Verification after each commit:** `cargo test -p <crate> && cargo clippy -p <crate> -- -D warnings -D deprecated`

**Final verification:** `cargo clippy --workspace -- -D deprecated` → zero warnings.

---

### Task 2: EpisodicLog recipe

**Files:**
- `crates/helios-memory/src/recipes/mod.rs` — add `pub mod episodic_log`
- `crates/helios-memory/src/recipes/episodic_log.rs`

**TDD tests (≥ 8):**
1. `test_episodic_log_record_returns_lsn`
2. `test_episodic_log_recall_by_keyword`
3. `test_episodic_log_recall_conversation_scoped`
4. `test_episodic_log_recall_rrf_scores`
5. `test_episodic_log_recall_empty_returns_empty`
6. `test_episodic_log_episode_kind_preserved`
7. `test_episodic_log_time_bounded_query`
8. `test_episodic_log_1k_episodes_perf` (p99 ≤ 200ms on 1k corpus)

**Commit:** `feat(memory): EpisodicLog recipe — append-only log with RRF hybrid recall`

---

### Task 3: ConversationDigest + Conversation compaction policy

**Files:**
- `crates/helios-memory/src/recipes/conversation_digest.rs`
- `crates/helios-memory/src/compaction/conversation.rs`

**TDD tests (≥ 8):**
1. `test_digest_compact_summarizes_oldest_50pct`
2. `test_digest_preserves_pinned_set`
3. `test_digest_provenance_for_unpack`
4. `test_digest_restore_latest_returns_most_recent`
5. `test_compaction_triggers_at_80pct_budget`
6. `test_compaction_pins_last_5_turns`
7. `test_compaction_pins_last_verify_report`
8. `test_compact_command_forces_compaction`

**Commit:** `feat(memory): ConversationDigest recipe + Conversation compaction policy`

---

### Task 4: ArtifactHistory recipe

**Files:**
- `crates/helios-memory/src/recipes/artifact_history.rs`

**TDD tests (≥ 6):**
1. `test_artifact_history_record_on_created_event`
2. `test_artifact_history_record_on_updated_event`
3. `test_artifact_history_search_by_description`
4. `test_artifact_history_ordered_by_hlc`
5. `test_artifact_history_diff_stats_stored`
6. `test_artifact_history_joins_list_versions`

**Commit:** `feat(memory): ArtifactHistory recipe — semantic index over artifact MVCC commits`

---

### Task 5: ProjectKnowledge recipe

**Files:**
- `crates/helios-memory/src/recipes/project_knowledge.rs`

**TDD tests (≥ 6):**
1. `test_project_knowledge_remember_stores_fact`
2. `test_project_knowledge_load_for_context_respects_budget`
3. `test_project_knowledge_confidence_ordering`
4. `test_project_knowledge_decay_reduces_rank`
5. `test_project_knowledge_evidence_episodes_linked`
6. `test_project_knowledge_consolidator_trigger`

**Commit:** `feat(memory): ProjectKnowledge recipe — distilled project-scoped facts`

---

### Task 6: Long-running Act + Subagent compaction policies

**Files:**
- `crates/helios-memory/src/compaction/long_running_act.rs`
- `crates/helios-memory/src/compaction/subagent.rs`
- `crates/helios-memory/src/compaction/mod.rs`

**TDD tests (≥ 6):**
1. `test_long_running_act_triggers_at_60pct`
2. `test_long_running_act_rolling_window`
3. `test_long_running_act_pins_scratchpad_plan_node_verify`
4. `test_subagent_compaction_fresh_window`
5. `test_subagent_compaction_brief_only_context`
6. `test_subagent_own_scratchpad_isolated`

**Commit:** `feat(memory): Long-running Act + Subagent compaction policies`

---

### Task 7: Citation chips frontend

**Files:**
- `studio/src-ui/src/components/memory/CitationChip.tsx`
- `studio/src-ui/src/components/memory/MemoryInspector.tsx`
- `studio/src-ui/src/components/chat/MessageBubble.tsx` — integrate chips under assistant replies

Citation chip formats:
- `[scratchpad:line N]` → opens scratchpad at line N
- `[ep:2026-04-21T13:42Z]` → opens MemoryInspector overlay
- `[artifact:pricing-v3#hunk-2]` → opens artifact diff at hunk

**TDD tests (≥ 6):**
1. `test_citation_chip_renders_scratchpad_format`
2. `test_citation_chip_renders_episode_format`
3. `test_citation_chip_renders_artifact_format`
4. `test_citation_chip_click_opens_memory_inspector`
5. `test_memory_inspector_shows_surrounding_context`
6. `test_memory_inspector_jump_to_session_link`

**Commit:** `feat(studio): citation chips — scratchpad/episode/artifact with jump-to-source`

---

### Task 8: Performance gates + /compact + /unpack

**Files:**
- `crates/helios-memory/benches/recall_perf.rs` — 10k episode corpus benchmark
- `studio/src-ui/src/components/chat/CompactToast.tsx`
- `studio/src-tauri/src/ipc/session.rs` — add compact/unpack IPC commands

**Tests (≥ 5):**
1. `bench_rrf_recall_10k_episodes_p99_under_200ms`
2. `bench_consolidation_freshness_under_60s`
3. `bench_scratchpad_load_under_50ms`
4. `test_compact_command_shows_toast`
5. `test_unpack_command_restores_digest`

**Commit:** `feat(memory): performance gates + /compact and /unpack commands`

---

## 6. Success Criteria Mapping

| SC | Requirements | Tasks |
|----|-------------|-------|
| SC1: Bridges dropped; `cargo clippy -- -D deprecated` passes | CONV-03, CONV-04 cleanup | T1 |
| SC2: 4 recipes implemented with auto-write + recall | REC-01..04 | T2-T5 |
| SC3: Compaction triggers at 80%/60%; pinned set correct; /compact + /unpack | REC-06..08, REC-02 | T3, T6, T8 |
| SC4: Citation chips render correctly; click navigates | REC-09 | T7 |
| SC5: Perf gates: p99 ≤ 200ms, freshness ≤ 60s, scratchpad ≤ 50ms | REC-10 | T8 |

---

## 7. Threat Model

| Risk | Mitigation |
|------|-----------|
| Bridge-drop breaks workspace mid-refactor | Atomic per-crate commits; each commit leaves its own crate green; workspace-level test after all 7 commits |
| Compaction loses user data | Digest preserves provenance via `citations: Vec<EpisodeId>`; /unpack restores via ConversationDigest::restore_latest |
| EpisodicLog unbounded growth | Nudge at 1M episodes; ProjectKnowledge decay evicts stale facts |
| ArtifactHistory oid mismatch with helios-vcs | VersionRef is `[u8; 20]` (gix oid) — same type used in both; no conversion needed |
| Citation chip XSS | Chip content is HLC timestamp / line number / artifact title — structured data, not raw HTML; React escapes on render |
