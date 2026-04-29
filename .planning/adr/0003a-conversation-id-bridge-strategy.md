---
status: accepted
date: 2026-04-29
amends: 0003-conversation-supra-session.md
supersedes: ADR-0003 §"Phase 17 is responsible for the migration ... in one atomic commit per crate"
---

# 0003a — ConversationId migration: bridge in alpha, clean cutover in beta

## Context

ADR-0003 (2026-04-28) introduces `ConversationId` as a supra-Session primitive and re-keys `ScratchpadPort`, `MemoryPort`, `Episode`, and `SessionMeta` off it. ADR-0003 §"Breaking changes" specifies a **51-file caller-surface migration** in **one atomic commit per crate**.

The 2026-04-29 v1.0 re-ladder (alpha / beta / v1.1) splits Phase 17 into:

- **Phase 17a** — alpha-blocking: ConversationId newtype + Scratchpad re-key + migration test green.
- **Phase 17b** — beta-blocking: Implement EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge recipes; compaction policies; citation chips for Episodes; **drop bridges**.

Phase 17a's "atomic per-crate cutover" wording in the original ADR conflicts with the alpha ship date. A single atomic 51-file caller cutover blocks alpha indefinitely if any caller surfaces a hidden bug — and the alpha ship gate (chat → artifact → memory) does not require the recipes 17b owns.

This ADR resolves the conflict.

## Decision

**v1.0-alpha (Phase 17a) ships ConversationId via `#[deprecated]` bridges over the 51-file caller surface.**

- New trait methods carry `conversation_id: ConversationId`.
- Old trait methods keyed by `session_id` only stay compiled, marked `#[deprecated(since = "1.0.0-alpha", note = "use *_by_conversation; removed in v1.0-beta per ADR-0003a")]`.
- Default bridge behavior: an old `session_id`-only call mints a single-session conversation (`ConversationId::new_single_session()`), preserving v0.1.0-alpha runtime semantics.
- Migration test `test_scratchpad_persists_across_sessions_in_conversation` MUST pass with the new APIs (alpha ship gate).
- All new code (Studio backend, new tests, new memory recipes) MUST use the new APIs only. Code review rejects new use of bridged surfaces.

**v1.0-beta (Phase 17b) drops every `#[deprecated]` bridge in atomic per-crate cutover commits.**

- One commit per crate (helios-core → helios-memory → helios-engine → helios-tools → studio/src-tauri), in topo-sort order.
- All callers updated; bridge functions removed.
- Re-runs the original ADR-0003 §"Breaking changes" 51-file migration spec verbatim, but on a code-base where every new caller (added between alpha and beta) is already on the new API. The migration is therefore strictly removal of bridges + cleanup, not type-system surgery.
- Specta TypeScript bindings regenerate cleanly — frontend types only ever saw the new surface.
- `xtask check-layers` passes throughout.

## Consequences

- **Pro:** Alpha ships on time without 51-file cutover risk. New code starts with the right API from day one. Bridge-removal in beta is mechanical (deletion + re-export removal), not migration surgery.
- **Pro:** ADR-0003's intent — Conversation as the canonical scope — is honored from alpha forward; the bridges are an internal compatibility detail, not a user-facing semantic split.
- **Con:** Two flavors of every affected method exist between alpha and beta (`scratchpad(SessionId)` deprecated + `scratchpad(ConversationId)` canonical). Code review must enforce "new code → new API only" or bridges become permanent.
- **Con:** Slightly larger `helios-core` binary during the alpha-to-beta window (deprecated methods are still compiled). Acceptable.
- **Risk:** A subtle bug where the bridge mints a fresh `ConversationId` per call (instead of one per Session lifetime) would break Scratchpad persistence. **Mitigation:** alpha migration test asserts that two calls within the same Session produce the same `ConversationId` via the bridge.

## Caller-surface inventory (alpha bridge owners)

The 51-file caller surface from ADR-0003 §"Breaking changes" is split into:

- **Phase 17a directly migrates (new API, no bridge):** `crates/helios-core/src/traits.rs`, `crates/helios-core/src/id.rs`, `crates/helios-core/src/lib.rs` (re-exports), `crates/helios-memory/src/lunaris_port.rs`, `crates/helios-engine/src/run.rs` (the loop entry), `crates/helios-engine/src/testing.rs` (test fixtures), and the new migration test.
- **Phase 17a leaves bridged (deprecated, still compiled):** every other file that currently calls `scratchpad(session_id)` or `MemoryPort::*(session_id, ...)` — Studio backend services, subagent path, verifier path, helios_md, hooks, policy, all integration tests inside helios-engine that aren't the migration test.
- **Phase 17b removes bridges and migrates the rest:** all of the above bridged files, atomically per crate.

## Hard rules

1. The alpha ship gate (`test_scratchpad_persists_across_sessions_in_conversation`) MUST pass against the new API, not the bridge.
2. Code review on alpha-window PRs (between alpha and beta) rejects any new call site against a `#[deprecated]` bridge. Repeat offenders trigger an `xtask deny-deprecated` lint flip.
3. Phase 17b is single-purpose: drop bridges. No new feature work in 17b commits. Recipes 2–5 (EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge) ship in 17b but in **separate commits after** the bridge-drop commits land.
4. If 17b discovers a caller that genuinely cannot migrate (e.g., FFI surface, third-party crate), it is escalated as a new ADR — not silently re-bridged.

## Relationship to other artifacts

- **ROADMAP.md** Phase 17a + 17b carry `**Source**: ... .planning/adr/0003-conversation-supra-session.md, .planning/adr/0003a-conversation-id-bridge-strategy.md`.
- **CONTEXT.md** terms `Conversation`, `Session`, `Scratchpad`, `Episode`, `Recipe`, `HLC` apply unchanged.
- **PROJECT.md** Key Decisions table gets a new row for ADR-0003a (2026-04-29).

## Verification at beta ship gate

- `cargo clippy --workspace -- -D deprecated` passes on the post-17b tree (no bridges remain to trigger the warn).
- `grep -rn "deprecated.*0003a\|new_single_session" crates/ studio/src-tauri/src/` returns zero hits in non-doc code.
- All 51-file caller-surface files (per ADR-0003 grep) reference `conversation_id` directly.
- Integration test `test_scratchpad_persists_across_sessions_in_conversation` continues to pass.
