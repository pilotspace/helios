---
phase: 09-memory-surface
plan: 09
subsystem: studio-ui
tags: [artifact-search, cross-session, mention-menu, ipc, debounce]
dependency_graph:
  requires: [09-04, 09-02]
  provides: [cross-session-artifact-search, use-artifact-search-hook]
  affects: [MentionMenu, ArtifactPort, artifact_list-IPC]
tech_stack:
  added: []
  patterns: [debounced-ipc-hook, cross-session-listing, title-substring-filter]
key_files:
  created:
    - studio/src-ui/src/hooks/use-artifact-search.ts
    - studio/src-ui/src/hooks/__tests__/use-artifact-search.test.ts
  modified:
    - crates/helios-tools-artifact/src/port.rs
    - crates/helios-tools-artifact/src/store.rs
    - studio/src-tauri/src/ipc/artifact.rs
    - studio/src-ui/src/ipc/bindings.ts
    - studio/src-ui/src/components/chat/MentionMenu.tsx
decisions:
  - "Added list_all() to ArtifactPort trait with default empty impl for backward compat"
  - "V1 cross-session search uses title-substring filter, not RRF-hybrid recall"
  - "project_id param accepted but ignored in v1 InMemoryArtifactStore (no project concept)"
metrics:
  duration: "16m 19s"
  completed: "2026-04-26T03:47:24Z"
  tasks_completed: 3
  tasks_total: 3
  files_created: 2
  files_modified: 5
  tests_added: 10
---

# Phase 09 Plan 09: @artifact Cross-Session Search Summary

Cross-session artifact search via debounced IPC title-substring filter with MentionMenu integration (MEM-S07 v1).

## Tasks Completed

| Task | Name | Commit | Key Changes |
|------|------|--------|-------------|
| 1 | Extend artifact_list IPC for cross-session queries | e2453eb | ArtifactPort::list_all, updated IPC signature, bindings, 7 new tests |
| 2 (RED) | Failing tests for useArtifactSearch hook | 9e1d6fc | 3 test cases verifying exports and type shape |
| 2 (GREEN) | Implement useArtifactSearch hook | 7619688 | 150ms debounced IPC hook with cleanup |
| fix | Add updated_at to ArtifactSummaryResponse | f7b2343 | Real timestamps for "Last used" display |
| 3 | Wire MentionMenu to cross-session search | 1581fd0 | Past Artifacts group, @artifact:[title] chips, empty state |

## Implementation Details

### Task 1: Backend Extension

Added `list_all(query, limit)` method to `ArtifactPort` trait with a default empty-vec implementation for backward compatibility. `InMemoryArtifactStore` overrides it to iterate all artifacts with case-insensitive title-substring filtering. The `artifact_list` IPC command now accepts `session_id: Option<String>`, `project_id: Option<String>`, and `query: Option<String>`. When `session_id` is None, it delegates to `list_all` for cross-session listing.

### Task 2: useArtifactSearch Hook (TDD)

Created via RED/GREEN TDD cycle. The hook provides `{ results, loading, search }` with:
- `search("")` clears results immediately (no IPC call)
- `search("query")` calls `artifactList(null, projectId, query)` after 150ms debounce
- Rapid successive calls only trigger one IPC call (timer reset pattern)
- Cleanup on unmount clears pending timers

### Task 3: MentionMenu Integration

Wired `useArtifactSearch` into MentionMenu's Artifacts category:
- CommandInput `onValueChange` calls `searchArtifacts(value)` when in artifacts category
- "Current Session" group shows session-scoped artifacts (existing behavior preserved)
- "Past Artifacts" group shows cross-session results, deduplicated by artifact ID
- Result rows: 16px filetype icon + title + "Last used [relative date]" (40px row height)
- Selecting inserts `@artifact:[title]` chip (backspace-atomic via existing MentionChipDisplay)
- Empty state: "No matching artifacts. Start a new conversation to create one."

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] MentionMenu call site backward compatibility**
- **Found during:** Task 1
- **Issue:** Updated `artifactList` IPC signature from 1 param to 3 params broke existing call in MentionMenu.tsx line 168.
- **Fix:** Updated existing call to `commands.artifactList(sessionId, null, null)` in Task 1.
- **Files modified:** studio/src-ui/src/components/chat/MentionMenu.tsx
- **Commit:** e2453eb

**2. [Rule 3 - Blocking] Bindings regeneration path issue in worktree**
- **Found during:** Task 1
- **Issue:** `cargo test export_bindings` writes bindings relative to CWD; in worktree the path resolution fails silently.
- **Fix:** Manually updated bindings.ts to match the new `artifactList(sessionId, projectId, query)` signature.
- **Files modified:** studio/src-ui/src/ipc/bindings.ts
- **Commit:** e2453eb

**3. [Rule 1 - Bug] lastUsed showed "just now" for all results**
- **Found during:** Post-task review
- **Issue:** `ArtifactSummaryResponse` lacked `updated_at` field; hook used `Date.now()` as proxy, so all results showed "just now".
- **Fix:** Added `updated_at: u64` to response struct (from `HlcStamp::wall_ms`), updated bindings and hook to use real timestamp.
- **Files modified:** artifact.rs, bindings.ts, use-artifact-search.ts
- **Commit:** f7b2343

## Known Stubs

None -- all stubs resolved.

## TDD Gate Compliance

- RED gate commit: 9e1d6fc `test(09-09): add failing test for useArtifactSearch hook`
- GREEN gate commit: 7619688 `feat(09-09): implement useArtifactSearch hook with 150ms debounce`
- REFACTOR gate: not needed (implementation was clean on first pass)

## Self-Check: PASSED

All files exist, all commits found, all key content verified.
