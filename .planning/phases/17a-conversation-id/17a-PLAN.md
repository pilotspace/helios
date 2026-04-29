# Phase 17a: ConversationId Newtype + Bridge

**Status:** PLANNED
**Milestone:** v1.0 Helios Studio (alpha-blocking)
**Requirements:** CONV-01, CONV-02 (alpha-scoped subset); CONV-03, CONV-04 structurally started (fields added) but recipe/fork semantics owned by 17b
**Source ADRs:** ADR-0003 (Conversation as supra-Session primitive), ADR-0003a (bridge strategy — READ FIRST)
**Depends on:** Phase 9 (memory surface UI ships against new API)

---

## 1. Phase Overview

ConversationId is the supra-Session primitive that lets a Scratchpad survive across sessions within the same conversation. Phase 17a introduces the newtype, re-keys the trait surface, and wraps the 51-file caller surface in `#[deprecated]` bridges so alpha ships without a big-bang migration.

### ADR-0003a Bridge Strategy Summary

- **New trait methods** carry `ConversationId` as the canonical scope.
- **Old trait methods** keyed by `SessionId` stay compiled, marked `#[deprecated(since = "1.0.0-alpha", note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a")]`.
- **Bridge default behavior:** deprecated methods consult a per-impl `SessionId -> ConversationId` memoization cache; first call per SessionId mints via `ConversationId::new_single_session()`. Subsequent calls for the same SessionId return the cached value. This prevents the "fresh ConversationId per call" bug flagged in ADR-0003a Risk.
- **Migration test** (`test_scratchpad_persists_across_sessions_in_conversation`) passes against the **new** API, not the bridge.
- **Phase 17b** (beta) drops all bridges in atomic per-crate commits.

---

## 2. Design Decisions (Locked for Execution)

### DD-1: Bridge Memoization Mechanism

Each `MemoryPort` implementation carries an `Arc<RwLock<HashMap<SessionId, ConversationId>>>` bridge cache. The deprecated method body:

1. Acquires read lock; checks cache for `session_id`.
2. On miss: acquires write lock, mints `ConversationId::new_single_session()`, inserts, delegates to the new `*_by_conversation` method.
3. On hit: delegates to the new method with the cached `ConversationId`.

Lock is never held across `.await` — the lookup is sync, the async delegation happens after lock release.

**Hard rule:** alpha-window code review forbids mixing new + old APIs for the same Session. If new code calls `scratchpad_by_conversation(conv_a)` and old bridged code generates a different `conv_b` for the same session, data splits silently.

### DD-2: Trait Surface Shape

- **New methods are abstract** (no default body) — every implementor must provide them.
- **Old methods gain `#[deprecated]` + a default body** that delegates through an internal `fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId` helper method added to the trait surface.
- `bridge_conversation_id` is itself `#[deprecated]` and has no default body — implementors that support the bridge (all alpha impls) override it with the `RwLock<HashMap>` cache; the method compiles out cleanly in 17b when bridges are dropped.
- `MockMemoryPort` and the inline `TestMemoryPort` in `traits.rs` tests implement `bridge_conversation_id` as `ConversationId::new_single_session()` (no caching needed — test scope is single-session).

### DD-3: Reconciled Wording

| ADR / Requirement wording | Actual code shape | Resolution |
|---|---|---|
| "SessionMeta gains `conversation_id`" (CONV-04) | `Session<S>` has fields directly; there is no `SessionMeta` struct | Add `conversation_id: ConversationId` field to `Session<S>` directly. The requirement's "SessionMeta" is informal shorthand. |
| "MemoryPort::recall gains a `by_conversation` filter" (CONV-03) vs "recall_by_conversation(...)" (success criterion 2) | Two different shapes | **Ship both:** add `conversation_id: Option<ConversationId>` to `RecallQuery` (CONV-03 filter) AND add `recall_by_conversation(ConversationId, RecallQuery)` convenience method that sets the filter and delegates to `recall`. The convenience method satisfies the success criterion; the filter field enables downstream recipe queries. |
| "Re-key ScratchpadPort" (CONV-02) | `ScratchpadPort` has no `scratchpad` method; the accessor is `MemoryPort::scratchpad(SessionId)` | The re-keying target is `MemoryPort::scratchpad`. The old signature becomes deprecated; the new signature is `MemoryPort::scratchpad_by_conversation(ConversationId) -> Arc<dyn ScratchpadPort>`. |

### DD-4: Deprecation Note Text (Pinned)

All deprecated signatures use exactly:

```rust
#[deprecated(
    since = "1.0.0-alpha",
    note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a"
)]
```

### DD-5: Backward-Compatible Serde

`Episode` and `RecallQuery` gain `conversation_id` fields with `#[serde(default)]` for backward compat with existing test fixtures and any serialized data from pre-17a phases.

### DD-6: Alpha-Window Deprecation Warning Strategy

Project standard is `cargo clippy --workspace -- -D warnings`, which treats `#[deprecated]` as errors. The 44 bridged caller files will all trigger deprecation warnings after Task 3. **Resolution for the alpha window:**

- Add `#![allow(deprecated)]` at the crate root of every consumer crate that still uses the old API: `helios-engine`, `helios-tools`, `helios-eval`, `helios-cli`, `helios-tui`, `studio/src-tauri/src/lib.rs`.
- This is applied in the same commit as Task 3 (trait surface change) to keep CI green.
- Phase 17b removes these `#![allow(deprecated)]` directives when bridges are dropped, then verifies `cargo clippy --workspace -- -D deprecated` passes (ADR-0003a beta verification gate).

---

## 3. Caller Surface Audit

### 3.1 File Count

`grep -rln "ScratchpadPort\|fn scratchpad\b\|MemoryPort" crates/ studio/src-tauri/src/` returns **51 files**, matching ADR-0003's count.

### 3.2 Inventory Split (per ADR-0003a Section "Caller-surface inventory")

**Phase 17a directly migrates (new API, no bridge) — 7 files:**

| File | Change |
|---|---|
| `crates/helios-core/src/id.rs` | Add `ConversationId` via `id_type!` macro + `new_single_session()` constructor |
| `crates/helios-core/src/traits.rs` | New abstract methods + `#[deprecated]` bridges with default bodies |
| `crates/helios-core/src/lib.rs` | Re-export `ConversationId` |
| `crates/helios-core/src/session.rs` | `Session<S>` gains `conversation_id` field; `Session::new` gains param |
| `crates/helios-core/src/memory.rs` | `Episode` + `RecallQuery` gain `conversation_id` field |
| `crates/helios-core/src/testing.rs` | `MockMemoryPort` + `MockScratchpadPort` updated for new trait surface |
| `crates/helios-memory/src/lunaris_port.rs` | `LunarisPort` implements new methods + bridge cache |

Plus the new migration test file.

**Phase 17a leaves bridged (deprecated, still compiles) — 44 files:**

All other files that call `scratchpad(session_id)`, `MemoryPort::project(session_id, ...)`, `build_context(session_id, ...)`, `compact(session_id)`, `as_of(session_id, ...)`, `wait_for_compaction(session_id, ...)`. These continue to compile via the default-body bridges. Includes:

- `crates/helios-engine/src/` — `run.rs`, `dispatch.rs`, `subagent.rs`, `verify_phase.rs`, `helios_md.rs`, `context.rs`, `testing.rs`
- `crates/helios-engine/tests/` — `e2e.rs`, `context_construct.rs`, `helios_md_compose.rs`, `reactive_compaction.rs`, `subagent.rs`
- `crates/helios-tools/src/` — `lib.rs`, `testing.rs`, `tools/edit.rs`, `tools/grep.rs`, `tools/read.rs`, `tools/write.rs`
- `crates/helios-tools/tests/integration_scratchpad.rs`
- `crates/helios-eval/src/` — `replay.rs`, `runner.rs`, `session_scope.rs`
- `crates/helios-eval/tests/` — all three integration tests
- `crates/helios-memory/` — `lib.rs`, `in_memory.rs`, `budget.rs`, `error.rs`, `source.rs`, benches
- `crates/helios-cli/src/` — `cli/mod.rs`, `cli/session.rs`, `sinks/ndjson.rs`
- `crates/helios-tui/src/panes/scrubber.rs`
- `studio/src-tauri/src/` — `ipc/memory.rs`, `ipc/session.rs`, `services/memory.rs`
- `crates/helios-core/tests/traits_compile.rs`
- `crates/helios-core/src/tool.rs` (ToolCtx.scratchpad field type unchanged — `Arc<dyn ScratchpadPort>`)

**Phase 17b removes bridges and migrates the rest** — all 44 bridged files, atomically per crate.

---

## 4. Task Breakdown

Five tasks, TDD-ordered. Per-crate atomicity (each commit leaves its own crate green); workspace-level `cargo test --workspace` green after Tasks 1, 2, 4, and 5. Task 3 intentionally breaks helios-memory (new abstract methods not yet implemented); Task 4 restores it.

### Task 1: ConversationId Newtype (helios-core::id)

**Requirement:** CONV-01
**Files modified:** `crates/helios-core/src/id.rs`, `crates/helios-core/src/lib.rs`
**Commit scope:** Pure addition, zero breakage

**Red tests (write first):**
- `test_conversation_id_roundtrip_display_parse` — display prefix `conv_`, parse roundtrip
- `test_conversation_id_from_str_rejects_missing_prefix` — `"deadbeef..."` fails with `ParseIdError::MissingPrefix`
- `test_conversation_id_new_single_session_is_unique` — two calls yield distinct values
- `test_conversation_id_serde_roundtrip` — JSON serialization is `#[serde(transparent)]`
- `test_conversation_id_distinct_from_session_id` — compile-check: cannot pass `ConversationId` where `SessionId` expected (existing pattern from `test_ids_are_distinct_types_compile_check`)

**Green implementation:**
```rust
// In id.rs:
id_type!(ConversationId, "conv", Uuid, Uuid::now_v7);

impl ConversationId {
    /// Mint a conversation ID for a single-session conversation.
    /// Used by deprecated bridge methods to assign a ConversationId
    /// when the caller only provided a SessionId.
    #[inline]
    #[must_use]
    pub fn new_single_session() -> Self {
        Self::new()
    }
}
```

**Re-export in lib.rs:**
```rust
pub use id::{
    AgentId, ConversationId, EpisodeId, HlcStamp, MessageId, PlanNodeId,
    SessionId, TaskId, ToolCallId, VerifyReportId,
};
```

### Task 2: Session<S> + Episode + RecallQuery Gain conversation_id

**Requirement:** CONV-03 (partial), CONV-04 (partial)
**Files modified:** `crates/helios-core/src/session.rs`, `crates/helios-core/src/memory.rs`, plus ALL cross-crate callers of `Session::new`
**Commit scope:** Struct field additions; `Session::new` gains a parameter; `Session::new_solo` compat constructor added; ALL existing callers rewritten to `new_solo` in the same commit so the workspace stays green

**Red tests (write first):**
- `test_session_carries_conversation_id` — `Session::new` with explicit `ConversationId`; accessor returns it
- `test_session_new_solo_mints_conversation_id` — `Session::new_solo` produces a valid `ConversationId` that differs per call
- `test_session_conversation_id_stable_across_transitions` — rebuild preserves `conversation_id`
- `test_episode_conversation_id_serde_default` — deserialize an Episode JSON without `conversation_id` field succeeds (backward compat via `#[serde(default)]`)
- `test_recall_query_conversation_id_filter` — `RecallQuery { conversation_id: Some(cid), .. }` serializes and deserializes

**Green implementation:**

In `session.rs`:
- Add `conversation_id: ConversationId` field to `Session<S>`.
- `Session::new(id, conversation_id, model, cwd)` — new parameter position (after `id`, before `model`).
- `Session::new_solo(id, model, cwd)` — compat constructor that mints `ConversationId::new_single_session()` internally. Per CONV-04 wording: "default helper `Session::new_solo()` mints a fresh ConversationId for single-Session conversations."
- Add `pub fn conversation_id(&self) -> ConversationId` accessor in the generic `impl<S: SessionState>`.
- Update `rebuild()` to copy `conversation_id`.
- **Rewrite ALL existing `Session::new(...)` call sites workspace-wide to `Session::new_solo(...)`** — including helios-engine, helios-eval, helios-cli, studio/src-tauri. This keeps the workspace green after this commit.

In `memory.rs`:
- `Episode` gains `pub conversation_id: Option<ConversationId>` with `#[serde(default)]`.
- `RecallQuery` gains `pub conversation_id: Option<ConversationId>` with `#[serde(default)]`.

### Task 3: New Trait Methods on MemoryPort (Abstract) + Deprecated Old Methods

**Requirement:** CONV-02, Success Criteria 2, 4
**Files modified:** `crates/helios-core/src/traits.rs`, `crates/helios-core/src/testing.rs`, plus crate roots of all consumer crates
**Commit scope:** Trait surface change — must update MockMemoryPort + inline TestMemoryPort in same commit. Also adds `#![allow(deprecated)]` at the crate root of every consumer crate (helios-engine, helios-tools, helios-eval, helios-cli, helios-tui, studio/src-tauri) per DD-6 to keep CI green under `-D warnings`.

**Design:** New methods and deprecated old methods land together because splitting them creates a window where the crate does not compile (old methods need the new methods to delegate to; new abstract methods break impls that don't provide them).

**Red tests (write first):**
- `test_memory_port_scratchpad_by_conversation_accessor` — new method returns `Arc<dyn ScratchpadPort>`
- `test_deprecated_scratchpad_bridges_to_new_method` — calling the old `scratchpad(session_id)` method on `MockMemoryPort` succeeds (bridge works)
- `test_bridge_conversation_id_stable_per_session` — two calls with same `SessionId` return same `ConversationId` (bridge invariant, success criterion 4)

**Green implementation:**

New abstract methods on `MemoryPort`:
```rust
/// Ingest an episode with explicit conversation scope.
async fn project_by_conversation(
    &self,
    session_id: SessionId,
    conversation_id: ConversationId,
    event: &AgentEvent,
) -> HeliosResult<Lsn>;

/// Build context window scoped to a conversation.
async fn build_context_by_conversation(
    &self,
    session_id: SessionId,
    conversation_id: ConversationId,
    budget_tokens: u32,
) -> HeliosResult<Vec<RetrievedEpisode>>;

/// Conversation-scoped compaction.
async fn compact_by_conversation(
    &self,
    conversation_id: ConversationId,
) -> HeliosResult<CompactionReport>;

/// Bi-temporal replay scoped to conversation.
async fn as_of_by_conversation(
    &self,
    conversation_id: ConversationId,
    hlc: HlcStamp,
) -> HeliosResult<Vec<Episode>>;

/// Conversation-scoped scratchpad accessor.
fn scratchpad_by_conversation(
    &self,
    conversation_id: ConversationId,
) -> Arc<dyn ScratchpadPort>;

/// Convenience recall scoped to conversation.
async fn recall_by_conversation(
    &self,
    conversation_id: ConversationId,
    query: RecallQuery,
) -> HeliosResult<Vec<Episode>>;

/// Reactive-compaction ordering gate, conversation-scoped.
async fn wait_for_compaction_by_conversation(
    &self,
    conversation_id: ConversationId,
    lsn: Lsn,
) -> HeliosResult<()>;

/// Bridge helper: resolve SessionId to ConversationId.
/// Implementors that support the deprecated bridge override this
/// with a memoizing cache. Returns a stable ConversationId per SessionId.
#[deprecated(
    since = "1.0.0-alpha",
    note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a"
)]
fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId;
```

Deprecated old methods (with default bodies):
```rust
#[deprecated(
    since = "1.0.0-alpha",
    note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a"
)]
async fn project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn> {
    #[allow(deprecated)]
    let cid = self.bridge_conversation_id(session_id);
    self.project_by_conversation(session_id, cid, event).await
}

// ... same pattern for build_context, compact, as_of, scratchpad, wait_for_compaction
```

**MockMemoryPort update (testing.rs):**
- Implement all new `*_by_conversation` methods delegating to the existing mock logic.
- Implement `bridge_conversation_id` as `ConversationId::new_single_session()` (no cache — test scope).
- Existing `MemoryPort` method impls become the deprecated default bodies; remove explicit overrides (they inherit the default).

**Inline TestMemoryPort update (traits.rs tests):**
- Same pattern: implement abstract new methods; `bridge_conversation_id` returns `ConversationId::new_single_session()`.

### Task 4: LunarisPort Implementation of New Trait Surface

**Requirement:** CONV-02 (production impl)
**Files modified:** `crates/helios-memory/src/lunaris_port.rs`, possibly `crates/helios-memory/src/in_memory.rs`
**Commit scope:** Production path for new API

**Red tests (write first):**
- `test_lunaris_port_scratchpad_by_conversation` — new method returns functioning scratchpad
- `test_lunaris_port_bridge_cache_memoizes` — two `bridge_conversation_id(same_sid)` calls return identical `ConversationId`
- `test_lunaris_port_bridge_cache_distinct_sessions` — different SessionIds produce different ConversationIds

**Green implementation:**

Add to `LunarisPort`:
```rust
struct LunarisPort {
    // ... existing fields ...
    /// Bridge memoization cache: SessionId -> ConversationId.
    /// Used only by deprecated methods; dropped in 17b.
    bridge_cache: Arc<RwLock<HashMap<SessionId, ConversationId>>>,
}
```

Implement all `*_by_conversation` methods by delegating to the existing Lunaris scratchpad/memory logic but keyed on `ConversationId` instead of `SessionId` (the Lunaris scratchpad key becomes `format!("helios:conversation/{conversation_id}")` instead of `format!("helios:session/{session_id}")`).

Implement `bridge_conversation_id`:
```rust
fn bridge_conversation_id(&self, session_id: SessionId) -> ConversationId {
    // Sync path — no .await, no lock held across async.
    {
        let r = self.bridge_cache.read().expect("bridge cache not poisoned");
        if let Some(cid) = r.get(&session_id) {
            return *cid;
        }
    }
    let cid = ConversationId::new_single_session();
    let mut w = self.bridge_cache.write().expect("bridge cache not poisoned");
    // Double-check after upgrade (another thread may have inserted).
    *w.entry(session_id).or_insert(cid)
}
```

Also update `InMemoryPort` with the same pattern.

### Task 5: Migration Test + Bridge Invariant Test + Specta Regen

**Requirement:** Success Criteria 3, 4, 5
**Files created:** `crates/helios-memory/tests/conversation_migration.rs` (or equivalent)
**Commit scope:** Test + binding regen

**Red tests (write first):**

1. **Migration test** (success criterion 3 — alpha ship gate):
```rust
#[tokio::test]
async fn test_scratchpad_persists_across_sessions_in_conversation() {
    // 1. Create ConversationId A.
    let conv_id = ConversationId::new();

    // 2. Create Session 1 with conv_id A.
    let session_1 = SessionId::new();
    let port = /* InMemoryPort or LunarisPort */;

    // 3. Write "hello" to scratchpad via new API.
    let sp1 = port.scratchpad_by_conversation(conv_id);
    sp1.write("notes.md", "hello").await.unwrap();

    // 4. "Close" session 1 (drop references).
    drop(sp1);

    // 5. Create Session 2 with same conv_id A.
    let session_2 = SessionId::new();
    assert_ne!(session_1, session_2);

    // 6. Read scratchpad via new API — must see "hello".
    let sp2 = port.scratchpad_by_conversation(conv_id);
    let content = sp2.read("notes.md").await.unwrap();
    assert_eq!(content, Some("hello".to_string()));
}
```

2. **Bridge invariant test** (success criterion 4):
```rust
#[tokio::test]
async fn test_bridge_conversation_id_stable_within_session() {
    let port = /* InMemoryPort with bridge cache */;
    let sid = SessionId::new();

    #[allow(deprecated)]
    let cid_1 = port.bridge_conversation_id(sid);
    #[allow(deprecated)]
    let cid_2 = port.bridge_conversation_id(sid);

    assert_eq!(cid_1, cid_2, "bridge must return same ConversationId for same SessionId");
}
```

3. **Specta TypeScript binding regeneration** (success criterion 5):
```bash
# Run in studio/src-tauri:
cargo build  # triggers build.rs Specta generation
# Verify: studio/src-ui/src/ipc/bindings.ts includes ConversationId type
# Verify: no type errors in frontend (deprecated traits are backend-only)
```

**Green implementation:** Tests drive the API exercised in Tasks 1-5. No new production code — only tests and binding regen.

---

## 5. Methods Deprecated by This Phase (Complete List)

All carry the pinned deprecation note: `"use *_by_conversation; removed in v1.0-beta per ADR-0003a"`.

| Trait | Old Method Signature | New Method Signature |
|---|---|---|
| `MemoryPort` | `project(&self, session_id: SessionId, event: &AgentEvent) -> HeliosResult<Lsn>` | `project_by_conversation(&self, session_id, conversation_id, event)` |
| `MemoryPort` | `build_context(&self, session_id: SessionId, budget_tokens: u32) -> HeliosResult<Vec<RetrievedEpisode>>` | `build_context_by_conversation(&self, session_id, conversation_id, budget_tokens)` |
| `MemoryPort` | `compact(&self, session_id: SessionId) -> HeliosResult<CompactionReport>` | `compact_by_conversation(&self, conversation_id)` — session_id dropped per ADR-0003 |
| `MemoryPort` | `wait_for_compaction(&self, session_id: SessionId, lsn: Lsn) -> HeliosResult<()>` | `wait_for_compaction_by_conversation(&self, conversation_id, lsn)` |
| `MemoryPort` | `as_of(&self, session_id: SessionId, hlc: HlcStamp) -> HeliosResult<Vec<Episode>>` | `as_of_by_conversation(&self, conversation_id, hlc)` |
| `MemoryPort` | `scratchpad(&self, session_id: SessionId) -> Arc<dyn ScratchpadPort>` | `scratchpad_by_conversation(&self, conversation_id)` |
| `MemoryPort` | `bridge_conversation_id(&self, session_id: SessionId) -> ConversationId` | (internal bridge helper — removed in 17b) |

`MemoryPort::recall` is NOT deprecated — it gains an `Option<ConversationId>` filter on `RecallQuery` instead. The convenience `recall_by_conversation` is an addition, not a replacement.

---

## 6. Success Criteria Mapping

| Success Criterion | Task | Verification |
|---|---|---|
| 1. `ConversationId(uuid::Uuid)` newtype in helios-core::id via `id_type!` with serde/display/parse/roundtrip tests + `new_single_session()` | Task 1 | 5 unit tests pass |
| 2. New trait surface + old signatures `#[deprecated]` | Task 3 | Trait compiles; deprecated methods have default bodies; MockMemoryPort + TestMemoryPort updated |
| 3. Migration test `test_scratchpad_persists_across_sessions_in_conversation` passes against new API | Task 5 | Integration test green |
| 4. Bridge invariant test: same `ConversationId` per deprecated call within session | Task 5 | Unit test green |
| 5. Specta TypeScript bindings regenerate; no frontend type breaks | Task 5 | `cargo build` in studio/src-tauri succeeds; bindings.ts includes `ConversationId`; no TS compile errors |

---

## 7. Risk Assessment

| Risk | Severity | Mitigation |
|---|---|---|
| Bridge mints fresh `ConversationId` per call (breaks Scratchpad persistence) | **HIGH** | DD-1 memoization cache + bridge invariant test (success criterion 4) |
| 51-file caller surface breaks silently during alpha | MEDIUM | Deprecated default bodies compile all existing code; `#![allow(deprecated)]` at consumer crate roots (DD-6) keeps CI green; 17b removes allows and flips to `-D deprecated` |
| `#[deprecated]` warnings break `cargo clippy -- -D warnings` | MEDIUM | DD-6: `#![allow(deprecated)]` at consumer crate roots applied in Task 3 commit; 17b removes |
| New code uses deprecated API instead of new API | MEDIUM | Code review hard rule (ADR-0003a #2); future `xtask deny-deprecated` lint escalation |
| `Session::new` signature change cascades across 6+ crates | MEDIUM | `Session::new_solo` compat constructor added in Task 2; all callers rewritten in same commit — workspace stays green |
| `#[serde(default)]` on Episode.conversation_id masks missing data | LOW | Alpha has no persisted production data; test fixtures explicitly set or omit the field |
| Lock contention on bridge cache under high concurrency | LOW | RwLock (readers don't block); bridge is a temporary alpha artifact; production new-API path has no lock |

---

## 8. Commit Plan

Per-crate atomicity; workspace coherence restored after Task 4. Tasks 1 and 2 are workspace-green individually. Task 3 breaks helios-memory (LunarisPort/InMemoryPort missing new abstract methods); Task 4 restores it. If shipping as PRs, Tasks 3+4 land as a single PR or Task 3 is helios-core PR and Task 4 is helios-memory PR merged immediately after.

Commits in order:

```
feat(core): add ConversationId newtype via id_type! macro                           [Task 1]
feat(core): add conversation_id to Session<S> + new_solo ctor + Episode + RecallQuery [Task 2]
feat(core): add *_by_conversation MemoryPort methods + deprecate old signatures      [Task 3]
feat(memory): implement new MemoryPort surface on LunarisPort + InMemoryPort         [Task 4]
test(memory): migration test + bridge invariant test + regen Specta bindings          [Task 5]
```

---

## 9. Out of Scope (Owned by 17b)

- Dropping `#[deprecated]` bridges and removing `#![allow(deprecated)]` crate-root directives
- `Session::resume(conversation_id, session_id)` and `Session::fork(parent_session_id)` semantics
- EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge recipes
- Compaction policies
- Episode citation chips
- `xtask deny-deprecated` lint flip
- Wiring real `ConversationId` through the engine loop (alpha uses `new_single_session()` everywhere)
