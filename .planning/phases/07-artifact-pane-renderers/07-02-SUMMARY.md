---
phase: 07-artifact-pane-renderers
plan: 02
subsystem: studio-ui
tags: [zustand, artifact-store, tdd, event-stream, tabs]
dependency_graph:
  requires: [07-01]
  provides: [useArtifactStore, artifact-event-wiring]
  affects: [use-event-stream, stores-index]
tech_stack:
  added: []
  patterns: [zustand-pure-store, fire-and-forget-fetch, dynamic-import-ipc]
key_files:
  created:
    - studio/src-ui/src/stores/artifact-store.ts
    - studio/src-ui/src/stores/__tests__/artifact-store.test.ts
  modified:
    - studio/src-ui/src/stores/index.ts
    - studio/src-ui/src/hooks/use-event-stream.ts
decisions:
  - "Static import for useArtifactStore in use-event-stream.ts (matches existing pattern)"
  - "closeTab activates previous tab at index-1 (browser/VS Code semantic)"
  - "Default pane width 576px (40% of 1440) as static constant, not viewport-derived"
  - "Fire-and-forget content fetch via dynamic import('../ipc/bindings') to avoid top-level Tauri dep"
metrics:
  duration: 336s
  completed: 2026-04-25T22:09:48Z
  tasks: 2/2
  files: 4
---

# Phase 07 Plan 02: Artifact Store + Event Wiring Summary

Zustand artifact store with tab management (open/close/switch/reorder), max 6 visible + overflow, ArtifactCreated/ArtifactUpdated event handlers, content fetch, and pane state -- all TDD-validated with 19 tests.

## Task Results

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 (RED) | useArtifactStore TDD tests | 95db2c7 | stores/__tests__/artifact-store.test.ts |
| 1 (GREEN) | useArtifactStore implementation | 3742d38 | stores/artifact-store.ts, stores/index.ts, stores/__tests__/artifact-store.test.ts |
| 2 | Wire artifact events into use-event-stream | 4598d16 | hooks/use-event-stream.ts |

## TDD Gate Compliance

- RED gate: `test(07-02)` commit 95db2c7 -- 19 tests, all failing (module not found)
- GREEN gate: `feat(07-02)` commit 3742d38 -- all 19 tests passing
- REFACTOR gate: not needed (clean implementation)

## Implementation Details

### useArtifactStore (artifact-store.ts)

**Tab Management:**
- `openTab`: adds artifact to tabs array, sets as active. If already open, switches without duplicating.
- `closeTab`: removes tab, activates previous tab (index-1 semantic). Last tab closes to null.
- `switchTab`: sets activeTabId.
- `reorderTabs`: splice-based move from fromIndex to toIndex.
- `visibleTabs()`: first 6 tabs. `overflowTabs()`: tabs 7+.
- `activeTab()`: computed selector returning current tab or null.

**Content & Display:**
- `setContent`: stores content and contentSize by artifact ID.
- `setPreviewMode`: toggles "preview"/"code" per artifact.
- `setPaneVisible`: shows/hides artifact pane.
- `setPaneWidth`: clamps to [300, viewportWidth-300].

**Event Handlers:**
- `handleArtifactCreated`: calls openTab, sets paneVisible=true (ART-01 auto-open), fires async content fetch via `commands.artifactGet`.
- `handleArtifactUpdated`: updates versionId on existing tab, re-fetches content. No-op for unknown artifacts.

**Content Fetch Pattern:**
Uses `import("../ipc/bindings").then(...)` (dynamic import) to avoid pulling `@tauri-apps/api/core` at module scope. This keeps the store testable without complex Tauri mocking and is consistent with fire-and-forget semantics.

### Event Stream Wiring (use-event-stream.ts)

Two new cases added to `handleEvent` switch:
- `artifact_created` -> `useArtifactStore.getState().handleArtifactCreated(event)`
- `artifact_updated` -> `useArtifactStore.getState().handleArtifactUpdated(event)`

Static import at top of file, matching the existing pattern for `useStreamStore` and `useMessageStore`.

## Decisions Made

1. **Static import pattern**: useArtifactStore imported at top of use-event-stream.ts (not dynamic), matching existing store imports.
2. **closeTab activation semantic**: activates tab at index-1 (Chrome/VS Code behavior). Closing index 0 activates new index 0. Closing last tab sets null.
3. **Default pane width as constant**: 576px (40% of 1440) is a static default, not derived from runtime viewport.
4. **Dynamic import for IPC in store**: `fetchArtifactContent` uses `import("../ipc/bindings")` to isolate Tauri dependency and enable clean testing with vi.mock.

## Deviations from Plan

None -- plan executed exactly as written.

## Verification

- 19 artifact store tests passing (tab CRUD, overflow, events, content, width, preview mode, reset)
- 122 total tests passing across entire test suite (0 regressions)
- All acceptance criteria grep checks pass

## Self-Check: PASSED

All files exist on disk. All 3 commit hashes verified in git log.
