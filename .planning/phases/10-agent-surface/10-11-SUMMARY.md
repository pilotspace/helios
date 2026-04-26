---
phase: 10-agent-surface
plan: 11
subsystem: studio-ui-rewind
tags: [rewind, checkpoints, agt-07, agt-08, keyboard-shortcuts, message-store]
dependency_graph:
  requires: [10-02, 10-04, 10-05]
  provides: [rewind-menu, checkpoint-indicator, use-rewind-hook, cmd-shift-z-shortcut, message-store-truncate-after]
  affects: [10-12]
tech_stack:
  added: []
  patterns: [tdd-red-green, zustand-getState-outside-react, dynamic-ipc-import, lucide-react-icons, radix-popover-tooltip]
key_files:
  created:
    - studio/src-ui/src/hooks/use-rewind.ts
    - studio/src-ui/src/components/chat/RewindMenu.tsx
    - studio/src-ui/src/components/chat/CheckpointIndicator.tsx
    - studio/src-ui/src/hooks/__tests__/use-rewind.test.ts
  modified:
    - studio/src-ui/src/stores/message-store.ts
    - studio/src-ui/src/hooks/use-keyboard-shortcuts.ts
    - studio/src-ui/src/ipc/bindings.ts
decisions:
  - Used dynamic import for IPC bindings in use-rewind to match existing hook pattern (avoids Tauri runtime dependency in tests)
  - Confirmation step omitted for "Summarize from here" (option 4) per UI-SPEC §9 — it inserts content rather than deleting it
  - Middle dot U+00B7 used in tooltip text per UI-SPEC copywriting contract (not period)
  - onRewind handler receives latest checkpointId so Shell.tsx can position RewindMenu without store access at shortcut level
  - Bindings regenerated via cargo test export_bindings (deviation: 10-05 did not regenerate after adding agent commands)
metrics:
  duration: 22m
  completed: 2026-04-26T00:00:00Z
  tasks: 2/2
  files: 7
---

# Phase 10 Plan 11: Rewind Menu + Checkpoint Indicators Summary

Rewind menu popover with 4 options and confirmation, checkpoint indicator dots in message margins, useRewind hook with IPC + store integration, Cmd+Shift+Z shortcut, and message-store truncateAfter action for checkpoint-based conversation rewind (AGT-07/AGT-08).

## Tasks Completed

### Task 1: useRewind hook + message-store truncateAfter (TDD)
- **Commit:** `eba5d48`
- **Files:** `studio/src-ui/src/hooks/use-rewind.ts`, `studio/src-ui/src/stores/message-store.ts`

Created `useRewind()` hook returning `rewindTo(checkpointId, mode)` and `getLatestCheckpoint()`.

`rewindTo` flow:
1. Validates `checkpointId` against agent-store (T-10-22 mitigation — returns early if not found)
2. Calls `commands.rewindToCheckpoint(id, mode)` via dynamic IPC import for all 4 modes
3. Calls `useAgentStore.getState().rewindTo(checkpointId)` to prune later checkpoints
4. For `"conversation"` and `"both"` modes: calls `useMessageStore.getState().truncateAfter(checkpoint.messageIds)`

`truncateAfter` addition to message-store: filters `messages` array to retain only entries whose IDs are in the provided `keepMessageIds` set. Empty array clears all messages.

8 TDD tests pass (RED gate confirmed "Cannot find module" + "truncateAfter is not a function"). 27 existing message-store tests pass (no regression).

### Task 2: RewindMenu, CheckpointIndicator, Cmd+Shift+Z
- **Commit:** `4eb0986`
- **Files:** `studio/src-ui/src/components/chat/RewindMenu.tsx`, `studio/src-ui/src/components/chat/CheckpointIndicator.tsx`, `studio/src-ui/src/hooks/use-keyboard-shortcuts.ts`

**RewindMenu:**
- 320px Radix Popover with `--bg-raised` surface, 12px radius, 8px padding
- 4 options with exact UI-SPEC labels and Lucide icons (MessageSquare, FileText, RotateCcw, Sparkles)
- Default focus on option 3 "Restore both" on open (via `useEffect` + `setTimeout` to wait for mount)
- Tab/Shift+Tab keyboard navigation between options; Escape dismisses
- Confirmation row for options 1-3: "This will remove [N messages / N artifact versions / both]. Confirm →" with accent text-button + Cancel
- Option 4 "Summarize from here" executes immediately (no confirmation — it inserts, doesn't delete)
- T-10-23 mitigated: user sees exact removal count before confirming

**CheckpointIndicator:**
- 4px dot, `--border-strong` color, in left margin of assistant messages
- Hover tooltip: "Checkpoint · [relative time]" (U+00B7 middle dot per copywriting contract)
- Left-click and right-click (with `preventDefault()` to suppress OS context menu) both open RewindMenu

**use-keyboard-shortcuts.ts:**
- Added `onRewind?: (latestCheckpointId: string) => void` to `ShortcutHandlers` interface
- Cmd+Shift+Z handler: reads `checkpoints` from agent-store, calls `onRewind(latest.id)` if checkpoints exist
- Shift+Tab is NOT present in this file (owned by Plan 10-06 in Composer.tsx — W-2 compliance)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Regenerated tauri-specta bindings.ts**
- **Found during:** Pre-task setup
- **Issue:** Plan's `use-rewind.ts` calls `commands.rewindToCheckpoint` but `bindings.ts` did not include the 6 agent IPC commands added in plan 10-05. The file header says "Auto-generated — regenerate: cargo test -p helios-studio" and the `export_bindings` test was never run after 10-05.
- **Fix:** Ran `cargo test -p helios-studio export_bindings` to regenerate bindings with all 6 agent commands.
- **Files modified:** `studio/src-ui/src/ipc/bindings.ts`
- **Commit:** `8278b90`

**2. [Rule 3 - Blocking] node_modules symlink for worktree**
- **Found during:** Running vitest in the worktree
- **Issue:** The worktree at `.claude/worktrees/agent-a6a0e3ce3a30ffafe/studio/src-ui/` has no `node_modules/` — git worktrees share the working tree but not symlinks to node_modules.
- **Fix:** Created symlink `studio/src-ui/node_modules -> ../../../../../../helios/studio/src-ui/node_modules` so vitest can resolve packages.
- **Impact:** Tests now run correctly from the worktree.

**3. [Rule 1 - Bug] Used direct module imports instead of @testing-library/react in tests**
- **Found during:** Task 1 RED phase
- **Issue:** Initial test file used `renderHook` from `@testing-library/react` which is not installed. Existing hook tests (e.g., `use-event-stream.test.ts`) test logic directly without the library.
- **Fix:** Rewrote tests to call hook functions directly via `useRewind()` outside React component context, matching the existing project pattern.

## Verification Results

- `npx vitest run src/stores/__tests__/message-store.test.ts`: 27 tests PASS
- `npx vitest run src/hooks/__tests__/use-rewind.test.ts`: 8 tests PASS
- `npx tsc --noEmit`: 2 errors (pre-existing in `HistoryStrip.tsx` and `use-version-history.test.ts` — not modified by this plan)
- Shift+Tab absent from `use-keyboard-shortcuts.ts`: confirmed via grep

## Self-Check: PASSED

All created files verified present. All commits verified in git log.

| Check | Result |
|-------|--------|
| `use-rewind.ts` exists | FOUND |
| `RewindMenu.tsx` exists | FOUND |
| `CheckpointIndicator.tsx` exists | FOUND |
| `use-rewind.test.ts` exists | FOUND |
| `truncateAfter` in message-store | FOUND |
| `onRewind` in use-keyboard-shortcuts | FOUND |
| `rewindToCheckpoint` in bindings.ts | FOUND |
| Commit `8278b90` (bindings regen) | FOUND |
| Commit `7ba58fa` (RED tests) | FOUND |
| Commit `eba5d48` (Task 1 GREEN) | FOUND |
| Commit `4eb0986` (Task 2) | FOUND |
