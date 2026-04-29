---
status: accepted
date: 2026-04-28
supersedes: implicit session-only model in helios-core v0.1.0-alpha
---

# 0003 — Conversation as a supra-Session primitive (re-keys Scratchpad off SessionId)

Helios introduces `ConversationId` as a first-class id newtype in `helios-core::id`. A **Conversation** is the lineage of one or more **Sessions** that share a `ConversationId`; the **Scratchpad** is keyed by `ConversationId`, not `SessionId`, so that a user resuming a chat days later in a fresh Session loads the same notes the agent took in earlier Sessions of the same Conversation. `Session::new(...)` takes a `ConversationId` (default = freshly minted = single-session conversation); forking or resuming a Conversation produces a new `SessionId` while keeping the existing `ConversationId`.

## Considered options

- **Conversation as supra-Session primitive (chosen):** Matches the user-facing mental model (`pricing-page-design` is one chat that survived across days, even if internally it was 4 Sessions). Pros: Scratchpad load on resume "just works"; cross-session recall has a natural scope; UI already conceives of "this chat" as one thing. Cons: migration of `helios-core::ScratchpadPort`, `MemoryPort`, `Episode` schema; current `traits.rs:281` and `memory.rs:63` shape changes; downstream crates must be updated.
- **Session-only (claude-code parity):** Pros: zero migration, smaller `helios-core`. Cons: scratchpad does not survive resume; "memory across sessions" must be reconstructed each time from EpisodicLog retrieval — slower, less reliable, harder to UI. Defeats the signature feature.
- **Conversation as a tag, not an id:** A `Vec<&'static str>` label on Sessions used by retrieval. Pros: cheapest. Cons: no referential integrity, no canonical Scratchpad owner, every recall query must filter-by-string.

## Consequences

- New newtype: `pub struct ConversationId(uuid::Uuid)` via the `id_type!` macro, alongside `SessionId`.
- `ScratchpadPort` re-keyed: `fn scratchpad(&self, conversation_id: ConversationId) -> Arc<dyn ScratchpadPort>`.
- `Episode` and `MemoryPort` carry `conversation_id` in addition to `session_id`; recall traits gain a `by_conversation` filter.
- `SessionMeta` gains `conversation_id: ConversationId`; `Session::new` accepts it; "fork" and "resume" semantics defined.
- A v1.0 phase task tracks the migration; existing engine tests using `SessionId::new()` in isolation continue to work because a Session without an explicit Conversation gets a freshly-minted `ConversationId`.
- This is the most code-reaching of the v1.0 decisions; recorded so future contributors don't try to "simplify" by collapsing back to session-only.

## Breaking changes

This is a public API change to `helios-core` traits already merged in phases 1–9. Runtime-level behavior is preserved (single-session conversations get a freshly-minted `ConversationId`), but **every implementor and every caller updates at the type level**. As of 2026-04-29 the affected surface is **51 files** (`grep -rln "ScratchpadPort\|fn scratchpad\b\|MemoryPort" crates/ studio/src-tauri/src/ | wc -l`). Concretely:

- **Trait method signatures change** in `helios-core::traits`:
  - `MemoryPort::project(&self, session_id, event)` → `(&self, session_id, conversation_id, event)`
  - `MemoryPort::build_context(&self, session_id, _)` → `(&self, session_id, conversation_id, _)`
  - `MemoryPort::compact(&self, session_id)` → `(&self, conversation_id)` — compaction is conversation-scoped
  - `MemoryPort::as_of(&self, session_id, hlc)` → `(&self, conversation_id, hlc)`
  - `MemoryPort::scratchpad(&self, session_id)` → `(&self, conversation_id)`
- **Episode schema** gains a `conversation_id` column / field; existing rows must be backfilled (one-shot migration from `session_id` since pre-migration every Session was its own Conversation).
- **Direct call sites updating** include: `crates/helios-engine/src/run.rs`, `dispatch.rs`, `subagent.rs`, `verify_phase.rs`, `helios_md.rs`, `testing.rs`; `crates/helios-engine/tests/*.rs` (helios_md_compose, reactive_compaction, context_construct); `crates/helios-core/src/tool.rs` (ToolContext.scratchpad), `testing.rs` (MockScratchpadPort, MockMemoryPort), `lib.rs` re-exports; `crates/helios-memory/src/lunaris_port.rs` (the production `LunarisPort`); plus Studio's `studio/src-tauri/src/` services that hold `Arc<dyn MemoryPort>`.
- **Session factory** `Session::new(...)` adds a `ConversationId` parameter (default = freshly minted via a `new_single_session()` constructor for backward-compatible test sites that don't care).

Phase 17 is responsible for the migration: introduce the newtype, add the field everywhere, run the backfill, update all 51 files in one atomic commit per crate, regenerate Specta TypeScript bindings. Do NOT split this across phases — partial migration leaves the type system half-converted and breaks the `cargo xtask check-layers` invariants.
