---
phase: 17a-conversation-id
plan: full
status: complete
commits:
  - 8a4df77 feat(core): add ConversationId newtype with new_single_session() constructor
  - 6398f5b feat(core): add conversation_id to Session, Episode, RecallQuery + new_solo compat constructor
  - 5403f32 feat(core): add *_by_conversation MemoryPort methods + deprecated bridges per ADR-0003a
  - cb3cdd4 test(memory): ConversationId migration + bridge invariant tests
  - 1e3851d feat(memory): implement bridge_conversation_id memoization on LunarisPort + InMemoryPort
---

# Phase 17a Summary: ConversationId Newtype + Bridge

## What was built

### Task 1: ConversationId newtype (8a4df77)

**Files modified:** `crates/helios-core/src/id.rs`, `crates/helios-core/src/lib.rs`

Added `ConversationId` to `helios-core::id` via the `id_type!` macro with prefix `"conv"` and `Uuid::now_v7` backing. The type is purely additive — no existing call sites were modified.

Key additions:
- `id_type!(ConversationId, "conv", Uuid, Uuid::now_v7)` in `id.rs`
- `ConversationId::new_single_session()` constructor — mints a fresh `ConversationId` for bridge code that only has a `SessionId`
- Re-exported from `crates/helios-core/src/lib.rs` alongside `SessionId`, `EpisodeId`, etc.

5 unit tests (all red-first):
1. `test_conversation_id_roundtrip_display_parse` — display prefix `conv_`, parse roundtrip
2. `test_conversation_id_from_str_rejects_missing_prefix` — `ParseIdError::MissingPrefix`
3. `test_conversation_id_new_single_session_is_unique` — two calls yield distinct values
4. `test_conversation_id_serde_roundtrip` — JSON serialization is transparent
5. `test_conversation_id_distinct_from_session_id` — type-safety compile check

**Net change:** 60 lines added, 2 modified (lib.rs re-export).

---

### Task 2: Session\<S\>, Episode, RecallQuery gain conversation_id (6398f5b)

**Files modified:** 33 files across `helios-core`, `helios-engine`, `helios-eval`, `helios-cli`, `helios-memory`, and all compile-fail fixtures.

`Session<S>` in `crates/helios-core/src/session.rs`:
- Added `conversation_id: ConversationId` private field
- `Session::new(id, conversation_id, model, cwd)` — explicit 4-arg constructor
- `Session::new_solo(id, model, cwd)` — backward-compat constructor that mints `ConversationId::new_single_session()` internally (satisfies CONV-04)
- `Session::conversation_id() -> ConversationId` accessor available in every state via the generic `impl<S: SessionState>`
- `rebuild()` copies `conversation_id` across all state transitions (Planning → Streaming → AwaitingTool → Verifying → Reflecting)

All existing `Session::new(...)` call sites across `helios-engine`, `helios-eval`, `helios-cli`, `helios-memory` benches and integration tests rewritten to `Session::new_solo(...)` in the same commit to keep the workspace green.

`Episode` in `crates/helios-core/src/memory.rs`:
- Added `pub conversation_id: Option<ConversationId>` with `#[serde(default)]` (DD-5: backward compat with legacy wire JSON)

`RecallQuery` in `crates/helios-core/src/memory.rs`:
- Added `pub conversation_id: Option<ConversationId>` with `#[serde(default)]` for optional conversation-scoped recall filtering (CONV-03)

Trybuild `.stderr` snapshots regenerated. 5 new tests, 639 total passing.

---

### Task 3: New MemoryPort trait surface + deprecated bridges (5403f32)

**Files modified:** 15 files including `crates/helios-core/src/traits.rs`, `crates/helios-core/src/testing.rs`, `crates/helios-engine/src/testing.rs`, `crates/helios-eval/src/session_scope.rs`, `crates/helios-memory/src/in_memory.rs`, `crates/helios-memory/src/lunaris_port.rs`, and 8 consumer crate roots.

8 new abstract methods added to `MemoryPort`:
- `project_by_conversation(session_id, conversation_id, event)` → `HeliosResult<Lsn>`
- `build_context_by_conversation(session_id, conversation_id, budget_tokens)` → `HeliosResult<Vec<RetrievedEpisode>>`
- `compact_by_conversation(conversation_id)` → `HeliosResult<CompactionReport>`
- `as_of_by_conversation(conversation_id, hlc)` → `HeliosResult<Vec<Episode>>`
- `scratchpad_by_conversation(conversation_id)` → `Arc<dyn ScratchpadPort>`
- `recall_by_conversation(conversation_id, query)` → `HeliosResult<Vec<Episode>>`
- `wait_for_compaction_by_conversation(conversation_id, lsn)` → `HeliosResult<()>`
- `bridge_conversation_id(session_id)` → `ConversationId` (deprecated bridge helper, no default body — every alpha impl must override)

6 original session-keyed methods deprecated with `#[deprecated(since = "1.0.0-alpha", note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a")]` and given default bodies that delegate through `bridge_conversation_id` (DD-4 pinned deprecation note text, DD-2 bridge shape).

All 10 `MemoryPort` implementations updated atomically:
- `helios-core`: `MockMemoryPort` and inline `TestMemoryPort` in `traits.rs` tests
- `helios-engine`: `NoopMemory` in `testing.rs` plus 3 integration test local impls (`context_construct.rs`, `helios_md_compose.rs`, `reactive_compaction.rs`)
- `helios-memory`: `InMemoryPort`, `LunarisPort` (Task 3 provides stubs; Task 4 provides real memoized bridge)
- `helios-eval`: `SessionScopedMemory<M>`

`MockMemoryPort` and `TestMemoryPort` implement `bridge_conversation_id` as `ConversationId::new_single_session()` (no cache — test scope is single-session, per DD-2).

Per DD-6: `#![allow(deprecated)]` added to 8 consumer crate roots (`helios-engine`, `helios-tools`, `helios-eval`, `helios-cli`, `helios-tui`, `helios-memory`, `studio/src-tauri`, `helios-cli/src/main.rs`) in the same commit to keep CI green under `cargo clippy --workspace -- -D warnings`. These directives are removed in Phase 17b when bridges are dropped.

3 new tests:
1. `test_memory_port_scratchpad_by_conversation_accessor`
2. `test_deprecated_scratchpad_bridges_to_new_method`
3. `test_bridge_conversation_id_returns_valid_id`

**Net change:** 866 lines added across the trait surface and all impls.

---

### Task 4: LunarisPort + InMemoryPort bridge memoization (1e3851d + cb3cdd4)

**Files modified:** `crates/helios-memory/src/lunaris_port.rs`, `crates/helios-memory/src/in_memory.rs`

`LunarisPort`:
- Added `bridge_cache: DashMap<SessionId, ConversationId>` field — lock-free concurrent reads
- `bridge_conversation_id` implemented via `DashMap::entry().or_insert_with(ConversationId::new_single_session)` — no `.await` held across any lock
- `scratchpad_by_conversation` keys the Lunaris scratchpad on `helios:conversation/{conversation_id}` instead of `helios:session/{session_id}`
- Bridge cache size surfaced in `Debug` impl

`InMemoryPort`:
- Added `bridge_cache: Mutex<HashMap<SessionId, ConversationId>>` field
- `bridge_conversation_id` uses double-checked locking with poison recovery via `unwrap_or_else(PoisonError::into_inner)` (no bare `.unwrap()` per code standards)
- Added `ConversationScratchpadAdapter` keyed on `helios:conv-fs/<cid>/<path>` — isolates scratchpad data per `ConversationId` across sessions sharing the same conversation
- `scratchpad_by_conversation` returns `ConversationScratchpadAdapter` instead of a stub with a random `SessionId`

6 new tests across both impls:
- `LunarisPort`: `bridge_cache_memoizes`, `bridge_cache_distinct_sessions`, `scratchpad_by_conversation_returns_functioning_handle`
- `InMemoryPort`: `bridge_cache_memoizes`, `bridge_cache_distinct_sessions`, `scratchpad_by_conversation_returns_functioning_handle`

All 1428 workspace tests passed after this task.

---

### Task 5: Migration tests + bridge invariant tests (cb3cdd4)

**Files created:** `crates/helios-memory/tests/conversation_migration.rs` (195 lines)

Migration tests (Success Criterion 3 — alpha ship gate, exercising the new API, not the bridge):
1. `test_scratchpad_persists_across_sessions_in_conversation` — write in session 1, read in session 2 with same `ConversationId`; data persists
2. `test_scratchpad_edit_persists_across_sessions` — edit in session 1 visible in session 2
3. `test_scratchpad_ls_persists_across_sessions` — `ls` in session 2 sees files written in session 1
4. `test_different_conversations_are_isolated` — conv A data invisible to conv B
5. `test_grep_persists_across_sessions` — grep in session 2 finds session 1 content

Bridge invariant tests (Success Criterion 4):
1. `test_bridge_invariant_same_session_returns_same_conversation_id` — memoization cache returns stable `ConversationId` per `SessionId`
2. `test_bridge_different_sessions_produce_different_conversations` — distinct `SessionId`s yield distinct `ConversationId`s
3. `test_bridge_returns_valid_conversation_id_format` — `conv_` prefix assertion

New API smoke test:
1. `test_new_api_does_not_use_bridge` — direct `ConversationId` works without the bridge

Specta TypeScript binding regeneration: `ConversationId` is not yet exposed in any IPC command or response type in Phase 17a, so no `bindings.ts` changes were required. The frontend-facing exposure is deferred to a later phase.

---

## Verification

- All 5 success criteria from 17a-PLAN.md §6 met:
  1. `ConversationId` newtype with 5 passing tests
  2. New trait surface compiled; deprecated methods have default bodies; all 10 impls updated
  3. Migration test `test_scratchpad_persists_across_sessions_in_conversation` green
  4. Bridge invariant `test_bridge_invariant_same_session_returns_same_conversation_id` green
  5. Specta bindings unaffected (no IPC exposure in 17a)
- 1428 workspace tests pass, 0 failures after Task 4
- `cargo clippy --workspace -- -D warnings` clean (DD-6 `#![allow(deprecated)]` directives active)
- `cargo fmt --check` clean

---

## ADR references

- `ADR-0003` (`0003-conversation-id.md`) — ConversationId as supra-Session primitive; scoping decision; 51-file caller surface audit
- `ADR-0003a` (`0003a-deprecation-bridge.md`) — phased deprecation strategy; bridge memoization invariant; DD-1 through DD-6 design decisions locked for execution; Phase 17b removes all bridges and flips clippy to `-D deprecated`

---

## Out of scope (owned by Phase 17b)

- Dropping `#[deprecated]` bridge default bodies and removing `#![allow(deprecated)]` crate-root directives
- `Session::resume(conversation_id, session_id)` and `Session::fork(parent_session_id)` semantics
- EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge recipes
- Compaction policies
- Episode citation chips
- `xtask deny-deprecated` lint flip
- Wiring real `ConversationId` through the engine loop (alpha uses `new_single_session()` everywhere)
