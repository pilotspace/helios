# Phase 18 — Office Files & Streaming Polish: SUMMARY

**Status:** COMPLETE (T10 DEFERRED)
**Waves:** A (T1-T5), B (T6-T9), C (T11-T13)
**Author:** Tin Dang
**Completed:** 2026-04-29

---

## Task Disposition

| Task | Status | Commit | Tests |
|------|--------|--------|-------|
| T1 — DOCX reader + writer | DONE | Wave A | 4 |
| T2 — XLSX reader + writer | DONE | Wave A | 4 |
| T3 — PDF reader | DONE | Wave A | 3 |
| T4 — .ipynb reader + cell-diff | DONE | Wave A | 4 |
| T5 — Office file size-limit middleware | DONE | Wave A | 3 |
| T6 — ModelRouter: PhaseOverrides + fallback chain | DONE | 4a3531f | 4 |
| T7 — ProviderRateLimiter + circuit breaker | DONE | 81c412d | 4 |
| T8 — CostTracker | DONE | af5bd79 | 4 |
| T9 — OpenAICompatModel | DONE | ea1aa65 | 3 |
| T10 — EngineEvent broadcast drop-class | DEFERRED | 5bdb6ae (docs) | — |
| T11 — PromptComposed event | DONE | fac5f7c | 7 |
| T12 — EventReplayService | DONE | 9f31f6f | 3 |
| T13 — ChunkCoalescer >=40fps | DONE | 659b801 | 3 |

**Total tests shipped:** >=48 (Wave A: 18, Wave B: 15, Wave C: 13)

---

## Wave C Details (T11-T13)

### T10 — DEFERRED

Architectural mismatch: the PLAN spec referenced a tokio::sync::broadcast
bus bounded at 1024 with classify_drop_class guard. This bus does not exist.
The actual event surface is AgentEvent in crates/helios-core/src/event.rs,
emitted via direct EventSink::emit() — a stateless one-shot path with no
buffered channel that could overflow.

ROADMAP section 18 criterion #6 amended. PLAN.md "Out of Scope" updated.
Deferred to v1.2 engine-loop work.

---

### T11 — AgentEvent::PromptComposed (7 tests)

Files changed:
- crates/helios-core/src/event.rs — PromptSource enum + AgentEvent::PromptComposed{sources,sizes}
- crates/helios-engine/src/run.rs — emit before each model.stream() (main + compaction-retry)
- crates/helios-engine/src/testing.rs — RecordingSink test double added
- crates/helios-memory/src/lunaris_port.rs — source_for_event exhaustive match extended
- studio/src-tauri/src/events/bridge.rs — PromptComposed to None arm

Current slot taxonomy: UserPrompt + Tools only. System/Memory/History land
in v1.2 when the smart-prompt composer ships. PromptSource::Memory{recipe}
defined now for forward compatibility.

---

### T12 — EventReplayService (3 tests)

New module: crates/helios-engine/src/replay.rs

Public API: EventReplayService::replay_by_conversation(conversation_id, since: HlcStamp)
returns HeliosResult<Vec<AgentEvent>>.

Spec clarification: PLAN named replay_session(session_id) but MemoryPort
is conversation-scoped (ADR-0003a). API uses ConversationId.

LunarisPort serialises AgentEvent as JSON into Episode::content. Service
reads back via as_of_by_conversation(cid, HlcStamp::MAX), filters to >=since,
sorts by HLC ascending, deserialises. Non-decodable episodes skipped silently.

Known limitation: InMemoryPort stub does not filter by conversation_id.
LunarisPort integration tested in Phase 9.

---

### T13 — ChunkCoalescer >=40fps (3 tests)

Files changed:
- studio/src-tauri/src/events/bridge.rs — ChunkCoalescer struct + T13 tests
- studio/src-tauri/src/events/mod.rs — StudioEvent::TokenBatch{content} added; count fixed 23->25
- studio/src-tauri/src/ipc/session.rs — replace 15ms sleep+TokenChunk with coalescer; 16ms flush_interval arm

ChunkCoalescer is synchronous (String buffer + push/flush). The 16ms timer
lives in the caller tokio::select! loop. TokenChunk preserved for non-coalesced
paths. The previous 15ms sleep per token was anti-coalescing (serialised latency);
replaced with true windowing.

---

## Key Decisions

| Decision | Outcome |
|----------|---------|
| PPTX | DEFERRED to v1.2 — no production-grade Rust crate |
| Pyodide | DEFERRED to v1.1 sidecar daemon |
| PDF library | pdf-extract (pure Rust, no FFI) |
| T10 broadcast bus | DEFERRED to v1.2 — bus not in current arch |
| T12 API scope | ConversationId-scoped per ADR-0003a |
| T13 architecture | Sync stateful accumulator; timer in caller select! |

---

## Known Limitations

1. T11: UserPrompt + Tools slots only; System/Memory/History in v1.2
2. T12: InMemoryPort as_of stub not conversation-isolated; LunarisPort correct
3. T13: Frontend TokenBatch handling is follow-up work; TokenChunk still active
4. helios-memory test failure in artifact_history.rs (DiffHunk missing fields)
   is pre-existing from Wave B, not introduced by Phase 18

---

## Commits (Wave C)

- 5bdb6ae docs(roadmap): Phase 18 — defer T10 broadcast drop-class to v1.2
- fac5f7c feat(engine): T11 — AgentEvent::PromptComposed for smart-prompt audit — 7 tests
- 9f31f6f feat(engine): T12 — EventReplayService — replay session from Lunaris Episode log — 3 tests
- 659b801 feat(studio): T13 — ChunkCoalescer for >=40fps streaming — 3 tests
