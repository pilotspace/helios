---
phase: 09-memory-surface
plan: 03
subsystem: studio-events
tags: [ipc, events, memory, specta, serde]
dependency_graph:
  requires: []
  provides: [StudioEvent::MemoryRecalled, StudioEvent::MemoryWritten, CitationHitResponse]
  affects: [studio/src-ui/src/ipc/bindings.ts]
tech_stack:
  added: []
  patterns: [Studio-local events bypassing AgentEvent bridge]
key_files:
  created: []
  modified:
    - studio/src-tauri/src/events/mod.rs
    - studio/src-tauri/src/events/bridge.rs
decisions:
  - "MemoryRecalled/MemoryWritten are Studio-local events emitted by MemoryService IPC handlers, not routed through AgentEvent bridge"
  - "CitationHitResponse uses i64 hlc_timestamp (unix ms) and f64 relevance_score for frontend consumption"
metrics:
  duration: 414s
  completed: "2026-04-26T02:59:03Z"
  tasks_completed: 2
  tasks_total: 2
  files_modified: 2
---

# Phase 09 Plan 03: StudioEvent Memory Variants Summary

**One-liner:** MemoryRecalled + MemoryWritten StudioEvent variants with CitationHitResponse type, serde round-trip and wire-format tests, Specta v2 Type derive for TS binding generation.

## Task Results

| Task | Name | Type | Commit(s) | Files |
|------|------|------|-----------|-------|
| 1 | Add MemoryRecalled and MemoryWritten StudioEvent variants | auto (TDD) | ed3d595 (RED), 813cfd0 (GREEN) | studio/src-tauri/src/events/mod.rs |
| 2 | Update bridge.rs for new event variants | auto | ead5f74 | studio/src-tauri/src/events/bridge.rs |

## What Changed

### studio/src-tauri/src/events/mod.rs

- Added `CitationHitResponse` struct with `source_title: String`, `snippet: String`, `hlc_timestamp: i64`, `relevance_score: f64` — all derive `Clone, Debug, Serialize, Deserialize, Type`
- Added `StudioEvent::MemoryRecalled { hits: Vec<CitationHitResponse> }` — rich citation data for inline citation chips (MEM-S03)
- Added `StudioEvent::MemoryWritten { summary: String, entry_id: String }` — toast-with-undo trigger (MEM-S05)
- Updated round-trip test variant count assertion from 16 to 18
- Added `test_memory_recalled_wire_format` — verifies `"type":"memory_recalled"` tag
- Added `test_memory_written_wire_format` — verifies `"type":"memory_written"` tag
- Added `test_citation_hit_response_round_trip` — serde round-trip for CitationHitResponse struct

### studio/src-tauri/src/events/bridge.rs

- Added module-level doc comment documenting that `MemoryRecalled` and `MemoryWritten` are Studio-local events emitted by `MemoryService` IPC handlers, not routed through `AgentEvent` bridge
- Existing `AgentEvent::Recalled` -> `StudioEvent::Recalled` mapping unchanged

## TDD Gate Compliance

- RED commit: `ed3d595` — tests reference non-existent types, compile fails (expected)
- GREEN commit: `813cfd0` — `CitationHitResponse` + 2 new variants added, all 15 event tests pass
- REFACTOR: not needed (clean implementation, no dead code)

## Verification

```
cargo test -p helios-studio --lib events -- --nocapture
  15 passed, 101 filtered out

cargo check -p helios-studio
  Finished dev profile - no errors, no warnings
```

## Deviations from Plan

None - plan executed exactly as written.

## Decisions Made

1. **Studio-local event pattern**: `MemoryRecalled` and `MemoryWritten` bypass the `AgentEvent` bridge entirely. They are emitted directly by `MemoryService` on the `Channel<StudioEvent>`. This keeps the engine's `Recalled` variant (count-only budget tracking) orthogonal to Studio's rich citation data.
2. **hlc_timestamp as i64**: Unix milliseconds matches Lunaris HLC convention and avoids chrono dependency in the frontend binding.
