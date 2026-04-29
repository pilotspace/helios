# Phase 20 — Recipes 6–11 (Extended Memory)

**Milestone:** v1.1  
**Crate:** `helios-memory` (extend; no new crates)  
**Depends on:** Phase 17b (recipes 1–5 + compaction policies shipped), Phase 17a (ConversationId bridges dropped)

---

## Goal

Implement the six v1.1 memory recipes designed in the blueprint (§7, rows 6–11):
`SemanticFacts`, `SkillMemory`, `ToolOutcomes`, `ErrorPatterns`, `UserPreferences`, `CrossSessionRecall`.
Each recipe follows the same pattern as the v1.0 recipes: a thin Rust struct backed by `MemoryPort`, typed metadata keys written into `Episode.metadata`, recipe-scoped post-filters on recall, and an optional compaction hook where the data shape warrants it.

---

## Disaster Avoidance (MANDATORY)

This phase touches `helios-memory` — the same crate that suffered a destructive cleanup incident during v1.0 (T2 files deleted across tasks). The following rules are **non-negotiable**:

1. **One recipe = one commit.** T1 through T6 each produce exactly one new file (`src/recipes/<name>.rs`) plus the corresponding `mod.rs` line addition. Zero other changes per commit.
2. **`mod.rs` additions are additive-only.** Never delete or reorder existing lines. Append only.
3. **T7 (compaction) and T8 (exports + integration tests) touch only files introduced in T1–T6 and the integration test file.** No recipe file may be modified by a task other than the one that introduced it, except T7 adding a compaction hook in `compaction/mod.rs` — and that hook is a purely additive `pub mod`.
4. **No "cleanup" commits.** If dead code warnings arise, suppress with `#[allow(dead_code)]` and open a follow-up ticket. Never delete another task's file to fix a warning.
5. **Review diff before every commit.** Run `git diff --name-only HEAD` and confirm the list matches exactly the expected files for that task.

---

## Crate Layout

Files added (all within `crates/helios-memory/`):

```
src/recipes/
    semantic_facts.rs        (T1)
    skill_memory.rs          (T2)
    tool_outcomes.rs         (T3)
    error_patterns.rs        (T4)
    user_preferences.rs      (T5)
    cross_session_recall.rs  (T6)
    mod.rs                   (6 additive lines, one per task)
src/compaction/
    extended.rs              (T7 — hooks for ErrorPatterns dedup + SkillMemory TTL expiry)
    mod.rs                   (one additive `pub mod extended;` line)
tests/
    recipes_extended.rs      (T8 — cross-recipe integration tests)
```

Precedent: every existing recipe (`episodic_log.rs`, `conversation_digest.rs`, `artifact_history.rs`, `project_knowledge.rs`) lives as a single file with inline `#[cfg(test)] mod tests`. Mirror that structure exactly.

---

## Task Breakdown

### T1: SemanticFacts

**File:** `src/recipes/semantic_facts.rs`

**Blueprint schema:** `{ user_id, fact, evidence, confidence }`

**Purpose:** Cross-project distilled facts about a user ("Tin prefers TOML for project config"). Lower scope than `ProjectKnowledge` (user-scoped, not project-scoped).

**Storage backend:**
- Lunaris namespace: derived stable `ConversationId` from `user_id` string via deterministic UUID v5 (same technique as `ProjectKnowledge::project_conversation_id`).
- Key shape in `Episode.metadata`:
  - `"helios.recipe"` = `"semantic_facts"`
  - `"helios.user_id"` = `<user_id string>`
  - `"helios.confidence"` = JSON number `0.0–1.0`
  - `"helios.evidence"` = JSON array of `EpisodeId` display strings

**Insert API:**
```rust
impl SemanticFacts {
    pub async fn record(
        &self,
        fact: String,
        evidence: Vec<EpisodeId>,
        confidence: f32,
    ) -> HeliosResult<EpisodeId>
}
```
Write phase: **Reflect** (consolidator fires after Reflect integrates verify results).

**Query API:**
```rust
pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<SemanticFact>>
pub async fn recall_above_confidence(
    &self,
    min_confidence: f32,
    k: usize,
) -> HeliosResult<Vec<SemanticFact>>
```

**Return type:**
```rust
pub struct SemanticFact {
    pub episode_id: EpisodeId,
    pub fact: String,
    pub evidence: Vec<String>, // EpisodeId display strings
    pub confidence: f32,
}
```

**Compaction interaction:** None. No TTL; deduplication of conflicting claims is a future consolidator concern.

**Tests (≥5):**
1. `record_persists_with_user_scoped_conversation_id` — `episode.conversation_id` equals stable derived ID.
2. `recall_returns_own_user_facts_only` — two users, assert cross-user isolation.
3. `recall_above_confidence_filters_correctly` — 3 facts at 0.3/0.7/0.9; threshold 0.6 returns 2.
4. `evidence_roundtrips_through_metadata`.
5. `zero_evidence_fact_accepted`.
6. `confidence_clamped_to_range` — outside `0.0–1.0` returns `HeliosError::InvalidArgument`.

---

### T2: SkillMemory

**File:** `src/recipes/skill_memory.rs`

**Blueprint schema:** `{ skill_id, key, value, hlc, ttl }`

**Purpose:** Per-skill state: cached results, learned heuristics, last-used parameters. Scoped by `skill_id` string. Supports TTL — expired entries are not returned on recall.

**Storage backend:**
- Stable `ConversationId` derived from `skill_id` string (same deterministic-UUID technique).
- `Episode.metadata` keys:
  - `"helios.recipe"` = `"skill_memory"`
  - `"helios.skill_id"` = skill_id
  - `"helios.skill_key"` = key
  - `"helios.ttl_unix_secs"` = JSON number (Unix timestamp when entry expires; `0` = no TTL)

**Insert API:**
```rust
pub async fn write(
    &self,
    key: String,
    value: String,
    ttl_secs: Option<u64>,
) -> HeliosResult<EpisodeId>
```
Write phase: **Act** (skill activates and caches its result).

**Query API:**
```rust
pub async fn read(&self, key: &str) -> HeliosResult<Option<String>>
pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<SkillEntry>>
```
`read` does an exact-key lookup (metadata filter on `"helios.skill_key"`); `recall` does hybrid RRF.

**Return type:**
```rust
pub struct SkillEntry {
    pub episode_id: EpisodeId,
    pub key: String,
    pub value: String,
    pub expires_at_unix_secs: Option<u64>,
}
```

**Compaction interaction:** TTL expiry hook in T7. The `ExtendedCompactor::expire_skill_memory` method scans all `SkillMemory` episodes for a skill, identifies entries whose `ttl_unix_secs` is non-zero and past `now()`, and omits them from recall results. Because `MemoryPort` has no delete API, expired entries are filtered at read time, not physically removed.

**Tests (≥5):**
1. `write_persists_with_skill_scoped_conversation_id`.
2. `read_returns_latest_value_for_key` — write same key twice, `read` returns second value.
3. `expired_entry_not_returned_by_read` — TTL 1s, sleep 2s (or mock `now`), assert `read` returns `None`.
4. `no_ttl_entry_not_expired` — ttl_secs `None`, always returned.
5. `cross_skill_isolation` — two skill_ids share no entries.
6. `recall_returns_unexpired_entries_only`.

**Note on TTL isolation:** inject `now_fn: Arc<dyn Fn() -> u64 + Send + Sync>` into `SkillMemory::new` (default: `|| unix_now()`). Tests pass a fixed-timestamp closure.

---

### T3: ToolOutcomes

**File:** `src/recipes/tool_outcomes.rs`

**Blueprint schema:** `{ session_id, tool_id, args, result, hlc, exit_code }`

**Purpose:** Index of tool calls and results, queryable by `tool_id` + path + exit-code. Powers "did `cargo test` pass yesterday?".

**Storage backend:**
- Stable `ConversationId` derived from `session_id` (session-scoped, unlike semantic/skill which are user/skill-scoped).
- `Episode.metadata` keys:
  - `"helios.recipe"` = `"tool_outcomes"`
  - `"helios.tool_id"` = tool name string
  - `"helios.exit_code"` = JSON number (0 = success, non-zero = failure, -1 = no exit code)
  - `"helios.session_id"` = session_id display string

**Insert API:**
```rust
pub async fn record(
    &self,
    tool_id: String,
    args: serde_json::Value,
    result: String,
    exit_code: i32,
) -> HeliosResult<EpisodeId>
```
Write phase: **Act** — auto-recorded on every `PostToolUse` event.

**Query API:**
```rust
pub async fn recall_by_tool(
    &self,
    tool_id: &str,
    k: usize,
) -> HeliosResult<Vec<ToolOutcome>>

pub async fn recall_failures(&self, k: usize) -> HeliosResult<Vec<ToolOutcome>>

pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<ToolOutcome>>
```

**Return type:**
```rust
pub struct ToolOutcome {
    pub episode_id: EpisodeId,
    pub tool_id: String,
    pub args: serde_json::Value,
    pub result: String,
    pub exit_code: i32,
}
```

**Compaction interaction:** None. ToolOutcomes are append-only; old entries are naturally ranked lower by HLC. No TTL, no merge.

**Tests (≥5):**
1. `record_persists_tool_id_in_metadata`.
2. `recall_by_tool_filters_to_named_tool`.
3. `recall_failures_returns_only_nonzero_exit`.
4. `cross_session_isolation` — two sessions, assert no cross-bleed.
5. `args_json_roundtrips` — complex nested `serde_json::Value` survives serialization.
6. `recall_semantic_query_matches_result_text`.

---

### T4: ErrorPatterns

**File:** `src/recipes/error_patterns.rs`

**Blueprint schema:** `{ signature, fix_episodes, occurrences, last_seen_hlc }`

**Purpose:** Recurring error signatures + fixes that worked. Drives `Reflect`'s revision quality. The consolidator writes a pattern entry after the same error → same fix is observed ≥ 3 times.

**Storage backend:**
- Global namespace: stable `ConversationId` derived from a fixed sentinel string `"helios:error-patterns"` (project-agnostic; error patterns are global heuristics).
- `Episode.metadata` keys:
  - `"helios.recipe"` = `"error_patterns"`
  - `"helios.signature"` = error signature string (first 256 bytes of error message normalized)
  - `"helios.occurrences"` = JSON number
  - `"helios.last_seen_hlc_wall"` = JSON number (HLC wall component as u64)
  - `"helios.fix_episodes"` = JSON array of EpisodeId display strings

**Insert API:**
```rust
pub async fn record_pattern(
    &self,
    signature: String,
    fix_episodes: Vec<EpisodeId>,
    occurrences: u32,
) -> HeliosResult<EpisodeId>
```
Write phase: **Reflect** (consolidator fires after Reflect, after verifier-fail → fix → pass cycle ≥ 3×).

**Query API:**
```rust
pub async fn find_by_signature(
    &self,
    signature: &str,
    k: usize,
) -> HeliosResult<Vec<ErrorPattern>>

pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<ErrorPattern>>
```

**Return type:**
```rust
pub struct ErrorPattern {
    pub episode_id: EpisodeId,
    pub signature: String,
    pub fix_episodes: Vec<String>,
    pub occurrences: u32,
    pub last_seen_hlc_wall: u64,
}
```

**Compaction interaction (T7):** `ExtendedCompactor::merge_error_patterns` — when `find_by_signature` returns multiple entries for the same signature, merge them: sum `occurrences`, union `fix_episodes`, keep latest `last_seen_hlc`. The merged entry is written as a new Episode (the old ones remain but score lower in recall). This deduplication runs at compaction time, not write time.

**Tests (≥5):**
1. `record_pattern_persists_signature`.
2. `find_by_signature_returns_matching_entries`.
3. `find_by_signature_cross_contamination` — two distinct signatures do not bleed.
4. `occurrences_stored_as_number_in_metadata`.
5. `fix_episodes_roundtrip_from_metadata`.
6. `recall_semantic_query_matches_signature_text`.

---

### T5: UserPreferences

**File:** `src/recipes/user_preferences.rs`

**Blueprint schema:** `{ user_id, key, value, source: Explicit | Inferred }`

**Purpose:** User-level preference store. Loaded at session start. Written explicitly on settings change or inferred on repeated user gestures.

**Storage backend:**
- Stable `ConversationId` derived from `user_id` (same as SemanticFacts pattern but separate namespace).
- `Episode.metadata` keys:
  - `"helios.recipe"` = `"user_preferences"`
  - `"helios.user_id"` = user_id
  - `"helios.pref_key"` = key string
  - `"helios.source"` = `"explicit"` | `"inferred"`

**Insert API:**
```rust
pub async fn set(
    &self,
    key: String,
    value: String,
    source: PreferenceSource,
) -> HeliosResult<EpisodeId>
```
Write phase: **Plan** (session start loads + infers preferences) and **Act** (explicit settings write).

**Query API:**
```rust
pub async fn get(&self, key: &str) -> HeliosResult<Option<Preference>>
pub async fn all(&self) -> HeliosResult<Vec<Preference>>
pub async fn all_explicit(&self) -> HeliosResult<Vec<Preference>>
```
`get` does latest-wins semantics: if multiple episodes match the same `pref_key`, return the one with the highest HLC wall.

**Types:**
```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PreferenceSource { Explicit, Inferred }

pub struct Preference {
    pub episode_id: EpisodeId,
    pub key: String,
    pub value: String,
    pub source: PreferenceSource,
}
```

**Compaction interaction:** None. Preferences are small and infrequent; no compaction hook.

**Tests (≥5):**
1. `set_and_get_roundtrip`.
2. `latest_wins_on_duplicate_key` — set key twice, `get` returns second value.
3. `cross_user_isolation`.
4. `all_explicit_excludes_inferred`.
5. `source_serde_roundtrip` — `Explicit` / `Inferred` round-trip through JSON metadata.
6. `get_missing_key_returns_none`.

---

### T6: CrossSessionRecall

**File:** `src/recipes/cross_session_recall.rs`

**Blueprint schema:** `{ project_id, candidate_episode, score, conversation_id, summary }`

**Purpose:** Surfaced retrieval candidates from past sessions of any conversation in a project. The "auto-citation" feature. Computed on Plan phase entry.

**Storage backend:**
- Stable `ConversationId` derived from `project_id` string (project-scoped, same pattern as `ProjectKnowledge`).
- `Episode.metadata` keys:
  - `"helios.recipe"` = `"cross_session_recall"`
  - `"helios.project_id"` = project_id
  - `"helios.candidate_episode_id"` = EpisodeId display string
  - `"helios.score"` = JSON number `0.0–1.0`
  - `"helios.source_conversation_id"` = ConversationId display string

**Insert API:**
```rust
pub async fn record_candidate(
    &self,
    candidate_episode: EpisodeId,
    source_conversation_id: ConversationId,
    score: f32,
    summary: String,
) -> HeliosResult<EpisodeId>
```
Write phase: **Plan** — computed at Plan-phase entry by the engine's cross-session retriever; results cached here for audit and UI citation chips.

**Query API:**
```rust
pub async fn top_k(&self, k: usize) -> HeliosResult<Vec<RecallCandidate>>
pub async fn recall(&self, query: &str, k: usize) -> HeliosResult<Vec<RecallCandidate>>
```

**Return type:**
```rust
pub struct RecallCandidate {
    pub episode_id: EpisodeId,          // the record episode
    pub candidate_episode_id: String,   // the referenced EpisodeId (display)
    pub source_conversation_id: String,
    pub score: f32,
    pub summary: String,
}
```

**Compaction interaction (T7):** `ExtendedCompactor::evict_low_score_candidates` — during project-level compaction, entries with `score < 0.2` older than 7 days (by HLC wall) are excluded from future `top_k` results (filter-at-read, not delete).

**Tests (≥5):**
1. `record_candidate_persists_with_project_scoped_cid`.
2. `top_k_returns_highest_scoring_first`.
3. `cross_project_isolation` — two project_ids do not bleed.
4. `score_and_source_conversation_id_roundtrip`.
5. `recall_semantic_query_matches_summary_text`.
6. `top_k_zero_returns_empty`.

---

### T7: Compaction Integration

**File:** `src/compaction/extended.rs` (new); one `pub mod extended;` line in `src/compaction/mod.rs`

**Scope:** Compaction hooks for the three recipes that warrant it:
- `ErrorPatterns` — merge duplicates by signature (same-key union on `fix_episodes` + sum `occurrences`).
- `SkillMemory` — TTL expiry filter (not physical delete; filter-at-read).
- `CrossSessionRecall` — evict low-score stale candidates (filter-at-read).

**`ExtendedCompactor` struct:**
```rust
pub struct ExtendedCompactor {
    port: Arc<dyn MemoryPort>,
    now_fn: Arc<dyn Fn() -> u64 + Send + Sync>,
}

impl ExtendedCompactor {
    pub async fn merge_error_patterns(
        &self,
        global_cid: ConversationId,
    ) -> HeliosResult<u32>  // returns number of merges written

    pub async fn expire_skill_memory(
        &self,
        skill_cid: ConversationId,
    ) -> HeliosResult<u32>  // returns number of expired entries filtered

    pub async fn evict_low_score_candidates(
        &self,
        project_cid: ConversationId,
        min_score: f32,
        max_age_secs: u64,
    ) -> HeliosResult<u32>
}
```

`ExtendedCompactor` does **not** implement `CompactionPolicy` — it is a utility struct invoked by the engine's compaction coordinator, not by the conversation-compaction trigger. This avoids coupling it to the `ConversationState` shape.

**Tests (≥5):**
1. `merge_error_patterns_deduplicates_same_signature`.
2. `merge_error_patterns_preserves_distinct_signatures`.
3. `expire_skill_memory_filters_expired_entries`.
4. `expire_skill_memory_preserves_unexpired`.
5. `evict_low_score_candidates_filters_stale_low_scores`.
6. `evict_low_score_candidates_preserves_high_scores`.

---

### T8: Public API Exports + Integration Tests

**Files modified:** `src/recipes/mod.rs` (verify all 6 mods present; no deletions), `src/lib.rs` (re-export `recipes::*` — additive only).  
**File added:** `tests/recipes_extended.rs`

**Integration test scenarios (cross-recipe):**
1. `semantic_facts_and_user_preferences_are_isolated_by_namespace` — same user_id, writes to both, no cross-bleed.
2. `tool_outcomes_and_error_patterns_coexist_in_same_session` — write ToolOutcome + ErrorPattern in same session, each recalls only its own.
3. `cross_session_recall_cites_episodic_log_episode` — EpisodicLog writes episode, CrossSessionRecall records its ID as a candidate, `top_k` returns it.
4. `skill_memory_ttl_expiry_via_extended_compactor` — SkillMemory write + `expire_skill_memory` run; expired entry absent from subsequent `read`.
5. `error_pattern_merge_via_extended_compactor` — two records with same signature + `merge_error_patterns` + `find_by_signature` returns merged entry.

---

## Dependencies

- `helios-core` — `Episode`, `RecallQuery`, `MemoryPort`, `ConversationId`, `EpisodeId`, `SessionId`, `HlcStamp`, `HeliosResult`. All already present.
- `serde`, `serde_json` — already in `helios-memory` `Cargo.toml`.
- `uuid` — for deterministic ConversationId derivation (already used by `project_knowledge.rs`).
- `async-trait` — already present.
- No new `Cargo.toml` dependencies required.

---

## Decisions Required

1. **`user_id` / `skill_id` types** — no `UserId`/`SkillId` newtype in `helios-core` yet. Use `String` for v1.1; add newtypes in a future core cleanup. `helios-memory` must not import from `helios-skill` (layering rule).
2. **SkillMemory clock injection** — `Arc<dyn Fn() -> u64 + Send + Sync>` field, defaulting to `|| unix_now()`. Avoids `mockall` dependency; tests pass a fixed-timestamp closure.
3. **ErrorPattern global namespace** — sentinel `"helios:error-patterns"` makes patterns machine-global. Accepted for v1.1; user-scoped patterns are v1.2 scope.
4. **No new `MemoryPort` methods** — `CrossSessionRecall::top_k` uses `recall_by_conversation` scoped to the derived project CID, then post-sorts by score. No new port method required.

---

## Test Strategy

- Each recipe file contains its own `#[cfg(test)] mod tests` with ≥6 tests; `StubPort` is copy-adapted per file (self-contained, no shared test helper until T8 proves it worthwhile).
- T7 uses a single `StubPort` covering all three compaction hooks.
- T8 (`tests/recipes_extended.rs`) uses one shared `StubPort` to verify cross-namespace isolation.
- `cargo test -p helios-memory` — no network, no Lunaris process.
- TTL tests inject `now_fn`; no `tokio::time::sleep`.
- TDD order: red (stub test) → green (implement) → remaining tests.

---

## Acceptance Criteria

1. `cargo test -p helios-memory --all-features` passes — zero failures.
2. `cargo clippy -p helios-memory -- -D warnings` passes — zero warnings.
3. `cargo fmt --check -p helios-memory` passes.
4. Each recipe module has ≥6 unit tests.
5. `tests/recipes_extended.rs` passes all 5 cross-recipe integration tests.
6. All 6 recipe files exist; none deletes or modifies a file introduced by a sibling task.
7. `ExtendedCompactor` has ≥6 unit tests.
8. No `.unwrap()` or `.expect()` in library code (tests may use `.expect("reason")`).
9. Every public type and method has a `///` doc comment.

---

## Estimated Effort

| Task | Effort |
|------|--------|
| T1 SemanticFacts | 0.5 d |
| T2 SkillMemory | 0.75 d |
| T3 ToolOutcomes | 0.5 d |
| T4 ErrorPatterns | 0.5 d |
| T5 UserPreferences | 0.5 d |
| T6 CrossSessionRecall | 0.5 d |
| T7 Compaction Integration | 0.75 d |
| T8 Exports + Integration Tests | 0.5 d |
| **Total** | **~4.5 engineer-days** |

---

## Risks

| Risk | Likelihood | Mitigation |
|------|-----------|------------|
| Cross-task file deletion (repeat of v1.0 T2 incident) | Medium | Disaster Avoidance section above; per-task diff gate in commit checklist |
| `StubPort` duplication across 6 recipe test modules | Low | Each module is self-contained (intentional); consider a `src/recipes/test_support.rs` internal module in T8 if duplication becomes unwieldy |
| `MemoryPort::recall_by_conversation` does not support metadata predicates | Low | All recipes use post-filter at read time (O(k)); acceptable for v1.1 corpus sizes; Phase 21 can add `metadata_filter` to the port trait |
| SkillMemory TTL filter complexity | Low | Filter-at-read, not delete; no state mutation required |
| `ConversationId` derivation collisions (different recipe namespaces, same derived UUID) | Very low | Each recipe uses a distinct prefix in its deterministic hash input; test explicitly covers cross-namespace isolation |
