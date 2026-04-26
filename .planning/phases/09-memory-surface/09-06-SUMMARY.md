---
phase: 09-memory-surface
plan: 06
subsystem: studio-ui
tags: [incognito, session-store, composer, memory-surface]
dependency_graph:
  requires: [09-02, 09-04]
  provides: [useIncognito-hook, incognito-session-state]
  affects: [Composer, session-store, tokens.css, globals.css]
tech_stack:
  added: []
  patterns: [zustand-set-immutability, fire-and-forget-ipc, css-custom-property-tokens]
key_files:
  created:
    - studio/src-ui/src/hooks/use-incognito.ts
  modified:
    - studio/src-ui/src/stores/session-store.ts
    - studio/src-ui/src/stores/__tests__/session-store.test.ts
    - studio/src-ui/src/components/chat/Composer.tsx
    - studio/src-ui/src/styles/tokens.css
    - studio/src-ui/src/styles/globals.css
decisions:
  - Static import of IPC bindings instead of dynamic import (no circular dep risk)
  - Inline style for Composer incognito treatment (matches existing Composer pattern, no cn() utility)
  - SlashMenu dispatch wired in Composer's onSelect callback (not in SlashMenu itself)
metrics:
  duration: 6m32s
  completed: 2026-04-26T03:35:15Z
  tasks_completed: 2
  tasks_total: 2
  files_created: 1
  files_modified: 5
---

# Phase 9 Plan 06: Incognito Mode — Session Store + Composer Treatment Summary

Per-session incognito mode with Zustand state tracking, useIncognito hook, and Composer visual treatment (ghost icon, gray border, tinted background).

## Task Results

| Task | Name | Commit | Key Files |
|------|------|--------|-----------|
| 1 (RED) | Incognito state tests | `1ec7d81` | session-store.test.ts |
| 1 (GREEN) | Incognito state implementation | `35a6f1d` | session-store.ts |
| 2 | useIncognito hook + Composer visual | `fd1048c` | use-incognito.ts, Composer.tsx, tokens.css, globals.css |

## Implementation Details

### Task 1: Session Store Incognito State (TDD)

Added `incognitoSessions: Set<string>` to `SessionState` with three methods:
- `toggleIncognito(sessionId)`: immutable Set toggle, returns new boolean state
- `isIncognito(sessionId)`: query incognito status, defaults false
- Cleanup in `removeSession` (deletes from Set) and `clearSessions` (resets Set)

Six tests cover: toggle ON, toggle OFF, unknown ID default, remove cleanup, clear cleanup, session isolation.

### Task 2: useIncognito Hook + Composer Treatment

**Hook** (`use-incognito.ts`): Reads `activeSessionId` and `incognitoSessions` from session store. Provides `isIncognito` boolean and `toggle()` callback. Toggle is optimistic (frontend first) with fire-and-forget IPC sync to backend via `commands.memoryToggleIncognito`.

**Composer visual treatment**:
- Ghost icon (16px, `--fg-secondary`) + "Incognito" label (12px/450) with 120ms fade-in
- Border: `--border-strong` (full-perimeter gray) when incognito active
- Background: `--color-incognito-tint` applied to composer container
- 150ms transition on border-color and background-color per UI-SPEC

**Slash command wiring**: `/incognito` command in SlashMenu dispatches `toggleIncognito()` via the Composer's `onSelect` handler.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Token] Added --color-incognito-tint CSS custom property**
- **Found during:** Task 2
- **Issue:** UI-SPEC references `--color-incognito-tint` but it was absent from tokens.css
- **Fix:** Added token in dark theme (`#1E1C1A`) and light theme override (`#EDEAE4`)
- **Files modified:** studio/src-ui/src/styles/tokens.css
- **Commit:** `fd1048c`

**2. [Rule 2 - Missing Keyframe] Added fadeIn keyframe animation**
- **Found during:** Task 2
- **Issue:** Ghost icon fade-in animation needs `@keyframes fadeIn` which did not exist
- **Fix:** Added fadeIn keyframe + `prefers-reduced-motion` media query to globals.css
- **Files modified:** studio/src-ui/src/styles/globals.css
- **Commit:** `fd1048c`

## TDD Gate Compliance

- RED gate: `test(09-06)` commit `1ec7d81` -- 6 tests written and verified failing
- GREEN gate: `feat(09-06)` commit `35a6f1d` -- all 6 tests passing
- No refactor gate needed (implementation was clean on first pass)

## Known Stubs

None -- all data flows are fully wired (store to hook to Composer, IPC to backend).

## Verification

- `npx vitest run src/stores/__tests__/session-store.test.ts`: 29 pass, 1 pre-existing time-dependent failure (unrelated `getGroupedSessions` test)
- `npx tsc --noEmit`: 0 errors in plan files (2 pre-existing errors in unrelated files)
- All acceptance criteria grep checks pass
