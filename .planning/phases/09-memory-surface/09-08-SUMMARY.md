---
phase: 09-memory-surface
plan: "08"
subsystem: studio-frontend
tags: [memory, event-stream, citations, toast, tdd]
dependency_graph:
  requires: [09-02, 09-03, 09-04]
  provides: [memory-event-handlers]
  affects: [use-event-stream.ts, memory-store, memory-toast]
tech_stack:
  added: []
  patterns: [zustand-getState, dynamic-import-ipc, vi-hoisted-mocks]
key_files:
  created: []
  modified:
    - studio/src-ui/src/hooks/use-event-stream.ts
    - studio/src-ui/src/hooks/__tests__/use-event-stream.test.ts
decisions:
  - "Map CitationHitResponse to CitationHit explicitly at the handler boundary to avoid coupling store types to IPC bindings"
  - "Use vi.hoisted() for mock declarations that are referenced in vi.mock() factories (vitest hoisting requirement)"
  - "Clarified default: comment to distinguish engine recalled (budget tracking) from Studio-local memory_recalled"
metrics:
  duration: "138s"
  completed: "2026-04-26"
  tasks_completed: 1
  files_modified: 2
---

# Phase 09 Plan 08: Memory Event Handler Wiring Summary

Wire `memory_recalled` and `memory_written` StudioEvent handlers into `handleEvent()` in `use-event-stream.ts`, connecting backend memory events to the frontend citation store and toast-with-undo system.

## What Was Built

Two new `switch` case handlers added to `handleEvent()`:

**`memory_recalled` (MEM-S03):** Maps `CitationHitResponse[]` hits to `CitationHit[]` and calls `useMemoryStore.getState().setCitations(activeMessageId, hits)` for the currently streaming message. Handles empty hit arrays (stores `[]`, never `undefined`). Only fires when `activeMessageId` is set.

**`memory_written` (MEM-S05):** Calls `showMemoryWriteToast(summary, onUndo, onManage)` so no memory write is silent. The undo callback performs a 3-step sequence: `commands.memoryDelete(entry_id)` → `useMemoryStore.getState().removeEntry(entry_id)` → `toast("Memory removed", { duration: 3000 })`. The manage callback dispatches `helios:open-settings` custom event with `{ tab: "memory" }`.

## TDD Gate Compliance

- RED gate commit `4c8533e`: 4 failing tests added (tests 9–12), original 8 pass
- GREEN gate commit `7e7449e`: all 12 tests pass

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Fixed vi.mock hoisting violation in test file**
- **Found during:** GREEN gate — test suite failed to load with `ReferenceError: Cannot access 'mockToast' before initialization`
- **Issue:** `vi.mock()` factories are hoisted to the top of the module by vitest, executing before `const mockToast = ...` declarations. The plan's prescribed test pattern used top-level `const` declarations referenced inside `vi.mock()` factories, which is a known vitest constraint.
- **Fix:** Moved all mock function declarations into `vi.hoisted(() => { ... })` so they are initialized in the hoisted phase, before mock factories run.
- **Files modified:** `studio/src-ui/src/hooks/__tests__/use-event-stream.test.ts`
- **Commit:** `7e7449e`

**2. [Rule 1 - Clarification] Updated default: case comment**
- **Found during:** Implementation review per advisor guidance
- **Issue:** Plan instruction to "remove recalled from the not consumed list" was based on a misread — the bindings explicitly state the engine `Recalled` variant (budget tracking) is a separate StudioEvent from the Studio-local `memory_recalled`. The comment accurately referred to the engine event.
- **Fix:** Updated comment to clarify the distinction: "Note: engine `recalled` (budget tracking) is distinct from the Studio-local `memory_recalled` handled above."
- **Files modified:** `studio/src-ui/src/hooks/use-event-stream.ts`
- **Commit:** `7e7449e`

## Known Stubs

None — both handlers are fully wired to real store actions and IPC calls.

## Threat Flags

None — `memory_recalled` and `memory_written` arrive via Tauri IPC (process-internal), consistent with threat model entry T-09-10 (accept disposition).

## Self-Check

### Created files
- N/A (no new files created)

### Modified files
- `studio/src-ui/src/hooks/use-event-stream.ts` — verified present
- `studio/src-ui/src/hooks/__tests__/use-event-stream.test.ts` — verified present

### Commits
- RED `4c8533e` — test(09-08): RED — failing tests for memory_recalled and memory_written handlers
- GREEN `7e7449e` — feat(09-08): GREEN — wire memory_recalled and memory_written event handlers

## Self-Check: PASSED
