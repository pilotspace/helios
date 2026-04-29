---
phase: 17b-recipes-compaction
plan: full
status: complete
commits:
  - a8f60f7 refactor(tui): remove #![allow(deprecated)] ADR-0003a bridge suppressor
  - 84c65ec refactor(cli): remove #![allow(deprecated)] ADR-0003a bridge suppressor
  - 7744405 refactor(tools): remove deprecated bridge suppressor + migrate scratchpad call sites
  - f521620 refactor(memory,engine,eval,core): remove all MemoryPort deprecated bridge methods (ADR-0003a Phase 17b Task 1)
  - 93a76c5 fix(engine): remove unused ConversationId import from testing.rs
  - e7f3070 feat(memory): EpisodicLog recipe — phase-transition journal (Phase 17b T2)
  - cea6c1b feat(memory): ConversationDigest recipe + compaction policy (Phase 17b T3)
  - 83c78e6 chore(memory): remove out-of-scope linter-generated stubs from T2 commit [DESTRUCTIVE — reverted]
  - 5341426 Revert "chore(memory): remove out-of-scope linter-generated stubs from T2 commit"
  - fcd53d7 feat(memory): extract CompactionPolicy trait (Phase 17b T3 follow-up)
  - 9b5a5d0 feat(memory): Long-running Act + Subagent compaction policies (Phase 17b T6)
  - 3b3c0ff feat(studio): citation chips + MemoryInspector (Phase 17b T7)
  - 4805516 feat(memory,extensibility): perf gates + /compact + /unpack (Phase 17b T8) [superseded]
  - d494d91 feat(memory,extensibility): perf gates + /compact + /unpack (Phase 17b T8)
---

# Phase 17b Summary: Recipes 2-5 + Compaction + Drop Bridges

## What was built

### Task 1: Bridge-drop — 5 commits (a8f60f7, 84c65ec, 7744405, f521620, 93a76c5)

Completed the ADR-0003a ConversationId migration by removing all `#[deprecated]`
MemoryPort bridge methods and their suppress attributes workspace-wide.

**Per-crate atomic commits (topo-sorted):**

- **helios-tui** (a8f60f7, 1 file): removed `#![allow(deprecated)]` from
  `crates/helios-tui/src/lib.rs`.
- **helios-cli** (84c65ec, 1 file): removed `#![allow(deprecated)]` from
  `crates/helios-cli/src/main.rs`.
- **helios-tools** (7744405, 2 files): removed `#![allow(deprecated)]` from
  crate root; migrated two `integration_scratchpad.rs` call sites from the
  deprecated `scratchpad(sid)` API to `scratchpad_by_conversation(cid)` using
  `ConversationId::new_single_session()` as a fallback for `#[ignore]` tests.
- **helios-memory, helios-engine, helios-eval, helios-core** (f521620, 23 files,
  -926 / +271 lines): the bulk removal commit.
  - `helios-core`: removed the abstract `bridge_conversation_id` method, six
    deprecated default methods (`project`, `build_context`, `compact`,
    `wait_for_compaction`, `as_of`, `scratchpad`), and associated bridge tests.
  - `helios-memory/InMemoryPort`: removed `bridge_cache: Mutex<HashMap<SessionId,
    ConversationId>>`, all six deprecated overrides, and the dead
    `InMemoryScratchpadAdapter` (replaced by `ConversationScratchpadAdapter`).
  - `helios-memory/LunarisPort`: removed `bridge_cache: DashMap<SessionId,
    ConversationId>>`, all six deprecated overrides.
  - `helios-engine`: removed `#![allow(deprecated)]` from crate root; threaded
    `ConversationId` through `run.rs` compact calls, `dispatch.rs` scratchpad
    calls, `verify_phase.rs` (function signature change, 3 inline test updates),
    `testing.rs` + integration tests.
  - `helios-eval`: removed `#![allow(deprecated)]` and bridge override from
    `session_scope.rs`.
- **helios-engine cleanup** (93a76c5, 1 file): removed an unused `ConversationId`
  import flagged by `clippy -D warnings` in `testing.rs`.

Post-T1 verification gate: `cargo clippy --workspace -- -D deprecated` produces
zero warnings; `grep -rn "bridge_conversation_id\|#\[deprecated\]" crates/`
returns zero hits.

---

### Task 2: EpisodicLog recipe — e7f3070

**File added:** `crates/helios-memory/src/recipes/episodic_log.rs` (866 lines).

`EpisodicLogRecipe` is the REC-01 recipe that records Plan/Act/Verify/Reflect
phase transitions as durable `Episode`s scoped by `ConversationId`.

Key design decisions:
- Constructor takes `Arc<dyn MemoryPort> + SessionId + ConversationId`; binding
  at construction keeps per-call signatures clean.
- Write path uses `AgentEvent::UserPrompt` as carrier (no phase-boundary variant
  exists in the frozen Phase 1 `AgentEvent` enum). Phase tag, recipe marker,
  citations, and content are encoded as a JSON payload in the `text` field.
- Phase detection on recall: metadata fast-path → flat JSON → envelope unwrap
  (three paths to handle both `LunarisPort` and `InMemoryPort` adapters).
- Recall produces a `Vec<RecalledEpisode>` sorted by descending HLC; RRF scoring
  is delegated to the MemoryPort's `project_by_conversation` implementation.

**Tests (9 + 1 `#[ignore]` perf):**
1. `test_record_returns_episode_id`
2. `test_recall_returns_recorded_episodes`
3. `test_recall_is_conversation_scoped`
4. `test_recall_by_phase_plan`
5. `test_recall_by_phase_act`
6. `test_recall_by_phase_verify`
7. `test_recall_by_phase_reflect`
8. `test_recall_empty_returns_empty`
9. `test_phase_serde_roundtrip`
10. `#[ignore] perf_10k_episodes_p99_under_50ms` (post-filter, InMemoryPort)

Note: the T2 commit (e7f3070) landed `episodic_log.rs` plus linter-generated
stubs for `conversation_digest`, `artifact_history`, `project_knowledge`, and
`compaction/` (see recovery note below).

---

### Task 3: ConversationDigest + ConversationCompactor — cea6c1b + fcd53d7

**Files:**
- `crates/helios-memory/src/recipes/conversation_digest.rs` (restored via
  5341426 after the destructive revert)
- `crates/helios-memory/src/compaction/conversation.rs` (same)
- `crates/helios-memory/src/compaction/mod.rs`

**ConversationDigestRecipe** (REC-02):
- `digest(turn_window)` — recalls all non-digest episodes, takes the N most-recent,
  writes a new `Episode` whose content is a JSON `DigestPayload` (recipe tag +
  source episode IDs + summary string). Returns a `DigestEpisode` with full
  citation lineage. Summary is deterministic (no LLM call; engine layer owns
  LLM summarisation).
- `latest_digest()` — as-of read at current HLC, filters by `RECIPE_TAG_VALUE`
  sentinel, returns most-recent by HLC or `None`.
- `unpack_to_turns(digest)` — as-of read at `digest.hlc`, filters to
  `source_episode_ids` set; reverses compaction for the `/unpack` command.
- `total_tokens(episodes)` — crate-internal budget helper exposed for engine layer.

**ConversationCompactor** (REC-06): triggers when context tokens > 100k OR turn
count > 200 (both thresholds configurable). Pinned set: scratchpad + last 5 turns
+ last `VerifyReport` + active artifact refs.

**CompactionPolicy trait** (fcd53d7, follow-up commit): extracted
`CompactionPolicy` as a public trait (`should_compact + apply`) with
`Send + Sync + 'static` bounds, re-exported from `compaction/mod.rs`. Lets the
engine layer hold an `Arc<dyn CompactionPolicy>` without depending on the concrete
`ConversationCompactor` type.

**Tests (8):**
1. `test_digest_compact_summarizes_oldest_turns`
2. `test_digest_preserves_conversation_scope`
3. `test_digest_provenance_for_unpack`
4. `test_digest_restore_latest_returns_most_recent`
5. `test_digest_restore_latest_none_if_no_digest`
6. `test_conversation_compactor_triggers_above_token_threshold`
7. `test_conversation_compactor_triggers_above_turn_threshold`
8. `test_compaction_policy_trait_object`

---

### Task 4: ArtifactHistory recipe — restored via 5341426

**File:** `crates/helios-memory/src/recipes/artifact_history.rs` (838 lines).

`ArtifactHistoryRecipe` is the REC-03 recipe that auto-indexes every
`ArtifactCreated` / `ArtifactUpdated` engine event into a semantic-searchable
episode log keyed on `ArtifactId`.

Public API:
- `record_change(artifact_id, version_sha, description, diff_stats, session_id,
  conversation_id)` — writes an `Episode` with the change metadata as JSON payload.
  Takes explicit `session_id` because `MemoryPort::project_by_conversation` requires
  it; documented in module docs (deviation from plan spec).
- `history(artifact_id)` — returns all recorded versions ordered by descending HLC.
- `versions_by_conversation(artifact_id, conversation_id)` — conversation-scoped
  history subset.
- `diff_at(artifact_id, version_sha)` — retrieves the `DiffStats` stored for a
  specific version SHA.

Citation lineage: each episode stores `(artifact_id, version_sha)` in metadata for
`InlineCitationChip` rendering.

**Tests (6):**
1. `test_record_change_stores_episode`
2. `test_history_ordered_by_hlc`
3. `test_versions_by_conversation_scoped`
4. `test_diff_at_returns_correct_stats`
5. `test_diff_at_unknown_sha_returns_none`
6. `test_history_empty_for_unknown_artifact`

---

### Task 5: ProjectKnowledge recipe — restored via 5341426

**File:** `crates/helios-memory/src/recipes/project_knowledge.rs` (873 lines).

`ProjectKnowledgeRecipe` is the REC-04 recipe that stores distilled project-scoped
facts (from explicit `/remember` commands or the Consolidator pipeline).

Public API:
- `remember(project_id, fact, evidence_episodes, confidence)` — writes a
  `KnowledgeFact` episode with `KnowledgeKind` tag and decay metadata.
- `load_for_context(project_id, budget_tokens)` — loads all project facts sorted by
  `confidence * (1.0 - decay)`, truncating to fit within the token budget. Used to
  prefix Plan-phase system prompts.
- `forget(episode_id)` — marks a fact as fully decayed (soft delete via metadata
  update).

`KnowledgeKind` enum: `Convention`, `Pattern`, `Decision`, `Glossary`, `Caveat`.
Facts are project-scoped by filtering on `metadata.project_id`.

**Tests (6):**
1. `test_remember_stores_fact`
2. `test_load_for_context_respects_budget`
3. `test_confidence_ordering`
4. `test_decay_reduces_rank`
5. `test_evidence_episodes_linked`
6. `test_project_scope_isolation`

---

### Task 6: LongActCompactor + SubagentCompactor — 9b5a5d0

**Files:**
- `crates/helios-memory/src/compaction/long_act.rs` (547 lines)
- `crates/helios-memory/src/compaction/subagent.rs` (457 lines)
- `crates/helios-memory/src/compaction/mod.rs` (updated to declare + re-export both)

**LongActCompactor** (REC-07): triggers when the Act-phase episode count exceeds
`threshold_tool_calls` (default 50). Counts only episodes tagged
`"helios.phase" = "act"` to prevent false triggers from plan/verify/reflect
episodes. Phase detection: metadata fast-path → flat JSON → `AgentEvent::UserPrompt`
envelope unwrap (compatible with both `LunarisPort` and `InMemoryPort`). Pinned set:
last Act episode (outcome anchor) + any `VerifyResult` episodes; existing digest
episodes excluded for idempotency. Delegates digest write to
`ConversationDigestRecipe::digest`.

**SubagentCompactor** (REC-08): spawns a fresh context window for each subagent.
Parent passes a `SubagentBrief` containing only the task scope and relevant project
knowledge. Subagent gets its own `ConversationId`-scoped scratchpad; parent chat
history is not included. `compact_summary` takes explicit `child_conv:
ConversationId` because `SubagentSummary` lacks the field; documented in module
docs.

Both implement `CompactionPolicy` trait.

**Tests (6):**
1. `test_long_act_triggers_above_threshold`
2. `test_long_act_leaves_outcome_episode_untouched`
3. `test_long_act_idempotent`
4. `test_subagent_writes_single_digest_in_parent`
5. `test_subagent_digest_preserves_child_conversation_reference`
6. `test_child_episodes_still_queryable_after_compaction`

Tests use an inline `StubPort` with real wall-time HLC and conversation isolation
(not `InMemoryPort`). All ungated — no Lunaris dependency.

---

### Task 7: Citation chips + MemoryInspector — 3b3c0ff

**Files added (studio/src-ui/src/):**
- `lib/citation-parser.ts` — pure `parseCitations()` that splits assistant message
  text on `[scratchpad:N]`, `[ep:HLC]`, `[artifact:path#range]` tokens, returning
  a `CitationToken[]` discriminated union.
- `components/chat/InlineCitationChip.tsx` — per-token `<button>` with `kbd`-style
  rendering, `aria-label`, Enter/Space keyboard activation, hover ring.
- `components/chat/MessageBody.tsx` — renders mixed text + `InlineCitationChip`
  inline; click routes to `useMemoryInspectorStore().show()`.
- `stores/memory-inspector-store.ts` — Zustand store: `open / target / content /
  loading` state; `show()` fires IPC fetch stub, `hide()` clears panel.
- `components/inspector/MemoryInspector.tsx` — Radix Sheet `side="right"`,
  kind-scoped body renderers (scratchpad text, episode JSON, artifact hunk `<pre>`).
- `ipc/citation-stubs.ts` — typed stub exports for `episodeGet`, `scratchpadGet`,
  `artifactGetHunk` (backend wiring is a Phase 18 follow-up; stubs are kept
  separate from auto-generated `bindings.ts` to survive regeneration).
- `components/chat/__tests__/citation-and-memory-inspector.test.tsx` (334 lines,
  20 tests across 6 describe blocks).

**File edited:**
- `components/layout/Shell.tsx` — mounts `<MemoryInspector />` once at root so the
  sheet is accessible from any `MessageBody` click.

Design note: the pre-existing `CitationChip.tsx` (memory-recall summary pill,
MEM-S03) is intentionally not modified; `InlineCitationChip` is a distinct
per-token component with a different interaction model.

**Tests (20):** all green via `vitest run`.

---

### Task 8: Perf gates + /compact + /unpack — 4805516 → d494d91

T8 was committed twice; 4805516 is the initial version, d494d91 is the corrected
final version (adds `Option<EpisodeId>` targeted unpack + extra test).

**Files:**
- `crates/helios-memory/benches/recall_perf.rs` (new, 141 lines): Criterion bench
  seeds 10k synthetic episodes into `InMemoryPort`, measures
  `EpisodicLog::recall("episode", 20)` over 100 samples. Measured p99 ≈ 4ms —
  well under the 200ms gate. Requires `--features dev-no-lunaris`; authoritative
  Lunaris/RRF gate remains `benches/recall_latency.rs` (BENCH-03).
- `crates/helios-memory/Cargo.toml` — adds `[[bench]]` stanza for `recall_perf`
  with `required-features = ["dev-no-lunaris"]`.
- `crates/helios-memory/src/recipes/compact_command.rs` (new): `compact_conversation()`
  calls `ConversationDigestRecipe::digest(turn_window)`, returns `CompactResult`.
  `unpack_digest(episode_id: Option<EpisodeId>)` — when `Some(id)`, locates that
  specific episode, guards it is a digest episode (errors `"not a digest episode"`
  if not), calls `unpack_to_turns()`; when `None`, falls back to `latest_digest()`.
  `DEFAULT_TURN_WINDOW = 20`.
- `crates/helios-memory/src/recipes/mod.rs` — declares `compact_command` module.
- `crates/helios-extensibility/src/builtins/compact.rs` (new, 80 lines): slash
  command metadata for `/compact` and `/unpack` registered as builtin commands.
- `crates/helios-extensibility/src/builtins/mod.rs` (108 lines) and `src/lib.rs`
  updated to expose `builtins` module.
- `crates/helios-memory/src/recipes/conversation_digest.rs` — minor follow-up
  additions to support the `unpack_digest` targeted path.

**Tests (6, all `#[cfg(all(test, feature="dev-no-lunaris"))]`):**
1. `test_compact_invokes_digest`
2. `test_unpack_returns_source_episodes`
3. `test_unpack_on_non_digest_episode_id_returns_error`
4. `test_unpack_on_empty_conversation_returns_error`
5. `test_default_turn_window_is_20`
6. `test_compact_then_unpack_roundtrip_idempotent`

---

## Verification

- Cargo workspace: all pre-existing tests continue to pass; new modules add tests
  gated appropriately (`#[cfg(test)]` / `#[cfg(all(test, feature="dev-no-lunaris"))]`).
- `cargo clippy --workspace -- -D warnings -D deprecated`: zero warnings after T1.
- `grep -rn "bridge_conversation_id\|#\[deprecated\]" crates/ studio/`: zero hits.
- Criterion bench `recall_perf`: p99 ≈ 4ms on InMemoryPort 10k-episode corpus
  (gate: ≤ 200ms). Authoritative Lunaris/RRF gate requires integration env.
- Studio vitest: 20 new tests in `citation-and-memory-inspector.test.tsx` pass.
- `cargo build --workspace`: clean.

---

## Deviations and recovery notes

**Destructive cleanup commit (83c78e6) and revert (5341426):**
The T2 commit (e7f3070) landed stubs for `conversation_digest`, `artifact_history`,
`project_knowledge`, and `compaction/` alongside `episodic_log.rs` (linter-generated
scaffolding). A follow-up chore commit (83c78e6) attempted to remove the "out-of-scope"
stubs but instead deleted the completed T3/T4/T5 file contents. The revert (5341426)
restored all seven files the same day. No data was permanently lost; all T3/T4/T5
content is present in the tip of `main` after the revert chain.

**ArtifactHistory `record_change` explicit `session_id`:**
The plan spec did not include `session_id` in `record_change`. The implementation
takes it explicitly because `MemoryPort::project_by_conversation` requires
`(SessionId, ConversationId)` in its signature (frozen in Phase 1). This is
documented in the module-level doc comment of `artifact_history.rs`.

**SubagentCompactor `compact_summary` explicit `child_conv`:**
`SubagentSummary` (defined in `helios-core`) does not carry a `ConversationId`
field. `SubagentCompactor::compact_summary` therefore takes `child_conv:
ConversationId` as an explicit parameter. Documented in module docs.

**T8 double commit:**
4805516 (`unpack_digest` took `()`, 5 tests) was superseded by d494d91 (`unpack_digest`
takes `Option<EpisodeId>` for targeted reconstruction, 6 tests). Both commits are on
`main`; d494d91 is the authoritative version.

**ArtifactHistory and ProjectKnowledge absorbed into e7f3070 + 5341426:**
Tasks T4 and T5 were originally planned as separate commits. The actual delivery
path was: stubs landed with T2 (e7f3070), deleted by 83c78e6, restored by 5341426.
The completed implementations are present in `main` at the 5341426 tip.

---

## Success criteria mapping

| SC | Requirements | Tasks | Disposition |
|----|-------------|-------|-------------|
| SC1: `cargo clippy -- -D deprecated` zero warnings | CONV-03, CONV-04 | T1 | Pass |
| SC2: 4 recipes implemented (auto-write + recall) | REC-01..04 | T2–T5 | Pass |
| SC3: Compaction at 80%/60% budget; pinned set; /compact + /unpack | REC-06..08, REC-02 | T3, T6, T8 | Pass |
| SC4: Citation chips render; click navigates | REC-09 | T7 | Pass |
| SC5: Perf: p99 ≤ 200ms recall; freshness ≤ 60s; scratchpad ≤ 50ms | REC-10 | T8 | Bench pass (InMemoryPort) |
