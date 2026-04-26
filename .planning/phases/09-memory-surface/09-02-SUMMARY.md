---
phase: 09-memory-surface
plan: 02
subsystem: studio-frontend
tags: [zustand, memory-store, toast, tdd, types]
dependency_graph:
  requires: []
  provides: [useMemoryStore, CitationHit, MemoryEntry, MemorySettings, showMemoryWriteToast]
  affects: [citation-chip, memory-settings-panel, event-stream-handler]
tech_stack:
  added: []
  patterns: [zustand-create-pattern, sonner-toast-custom, tdd-red-green]
key_files:
  created:
    - studio/src-ui/src/types/memory.ts
    - studio/src-ui/src/stores/memory-store.ts
    - studio/src-ui/src/stores/__tests__/memory-store.test.ts
    - studio/src-ui/src/lib/memory-toast.tsx
  modified: []
decisions:
  - Added clearMemory() to memory store for test isolation (Rule 2)
  - Used spy-only toast testing (vi.mock sonner) + recursive text extraction instead of @testing-library/react (not in deps)
  - Toast .tsx extension for JSX return in toast.custom render function
metrics:
  duration_minutes: 7
  completed: 2026-04-26T02:57:00Z
  tests_added: 10
  tests_passing: 10
---

# Phase 9 Plan 2: Memory Store + Types + Toast Utility Summary

Zustand memory-store with citation hits per message, entry CRUD with search/filter, and sonner toast-with-undo for memory writes -- all via TDD red/green cycle.

## What Was Built

### types/memory.ts
Three interfaces matching the Lunaris Episode schema for frontend consumption:
- **CitationHit**: `source_title`, `snippet`, `hlc_timestamp`, `relevance_score` -- used by citation chips to show which memories were recalled
- **MemoryEntry**: 8 fields including bi-temporal timestamps (`valid_time`, `transaction_time`, `superseded_at`) -- used by Settings panel CRUD
- **MemorySettings**: `storage_path`, `paused_projects`, `global_memory_enabled` -- consumed by memory settings panel

### stores/memory-store.ts
Zustand store following the established `create<T>()((set, get) => ...)` pattern from `session-store.ts`:
- **Citations**: `setCitations(messageId, hits)` stores citation arrays keyed by message ID; `getCitations(messageId)` returns hits or empty array (never undefined)
- **Entries CRUD**: `loadEntries()` replaces array, `addEntry()` appends, `removeEntry(id)` filters, `updateEntry(id, content)` modifies in place
- **Search/Filter**: `setSearchQuery(query)` + `getFilteredEntries()` performs case-insensitive content substring match
- **Reset**: `clearMemory()` resets all state (deviation: added for test isolation per Rule 2)

### lib/memory-toast.tsx
`showMemoryWriteToast(summary, onUndo, onManage)` fires `toast.custom()` with:
- Accent left-border (4px `--color-accent`)
- BookmarkPlus icon in `--color-success`
- Summary truncated to 48 chars with "..." ellipsis
- "Undo" button: calls `onUndo()` then `toast.dismiss(id)`
- "Manage" button: calls `onManage()`
- Auto-dismiss: 6000ms
- Returns toast ID for programmatic dismissal

### Test Suite (10 tests)
Tests 1-3: Citation management (set, clear, unknown ID returns [])
Tests 4-8: Entry CRUD + search/filter
Tests 9-10: Toast mock verification (toast.custom call args, duration, truncation, rendered copy contract)

## TDD Gate Compliance

- RED commit: `d1a11fd` -- `test(09-02): add failing tests for memory store + toast utility` (10/10 fail)
- GREEN commit: `33e2a2c` -- `feat(09-02): implement memory store + types + toast utility` (10/10 pass)
- REFACTOR commit: `c0b7843` -- `test(09-02): tighten truncation assertion in toast test` (10/10 pass, strengthened Test 9)

## Deviations from Plan

### Auto-added (Rule 2)

**1. [Rule 2 - Correctness] Added clearMemory() to memory store**
- **Found during:** Test infrastructure setup
- **Issue:** No reset method in the plan's store interface; tests would leak state across test cases (same pattern as session-store's `clearSessions()`)
- **Fix:** Added `clearMemory()` method that resets `citationsByMessage`, `entries`, and `searchQuery` to initial values
- **Files modified:** `studio/src-ui/src/stores/memory-store.ts`
- **Commit:** `33e2a2c`

### Design Decisions

**2. Toast testing approach: spy-only with recursive text extraction**
- `@testing-library/react` is not in project deps; adding it would be a scope expansion
- Tests mock `sonner` via `vi.mock()`, capture the render function from `toast.custom()` calls, invoke it with a mock ID, and recursively extract text content from the React element tree
- This verifies the copy contract ("Saved:", summary, "Undo", "Manage") without DOM rendering

## Known Stubs

None. All exports are fully implemented and tested.

## Self-Check: PASSED

- [x] All 4 created files exist on disk
- [x] RED commit `d1a11fd` found in git log
- [x] GREEN commit `33e2a2c` found in git log
- [x] `CitationHit` exported from types/memory.ts with 4 fields
- [x] `useMemoryStore` exported from stores/memory-store.ts
- [x] `showMemoryWriteToast` exported from lib/memory-toast.tsx
- [x] Toast duration: 6000ms
- [x] Summary truncation: slice(0, 48) + "..." when > 48 chars
- [x] File extension is .tsx (not .ts)
- [x] TypeScript: No errors found
- [x] 10/10 tests pass
