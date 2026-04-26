---
phase: 10-agent-surface
plan: 12
subsystem: studio-ui
tags: [spend-cap, settings, agt-13, agent-surface]
dependency_graph:
  requires: [10-02, 10-04, 10-05]
  provides: [SpendCapPanel, SettingsOverlay-agent-tab]
  affects: [studio/src-ui/src/components/settings, studio/src-ui/src/stores/agent-store]
tech_stack:
  added: []
  patterns: [zustand-selector, inline-style-css-vars, shadcn-tabs-extension]
key_files:
  created:
    - studio/src-ui/src/components/settings/SpendCapPanel.tsx
  modified:
    - studio/src-ui/src/stores/agent-store.ts
    - studio/src-ui/src/components/settings/SettingsOverlay.tsx
    - studio/src-ui/src/components/settings/index.ts
decisions:
  - IPC setSpendCap stubbed with TODO comment because commands.setSpendCap absent from bindings.ts on this wave base (10-05 dep not yet merged)
  - Extended agent-store with setSpendCapEnabled(enabled: boolean) to support toggle because setSpendCap hardcoded enabled=true
metrics:
  duration: ~15m
  completed: 2026-04-26
  tasks_completed: 2
  files_modified: 4
---

# Phase 10 Plan 12: Spend Cap Settings Panel Summary

## One-liner

Spend cap UI with enable toggle, dollar cap input, fallback model dropdown, progress bar, and graceful-downgrade copy — integrated into SettingsOverlay Agent tab.

## What Was Built

### Task 1: SpendCapPanel component (`8d72c99`)

New component `studio/src-ui/src/components/settings/SpendCapPanel.tsx` providing:

- **Enable toggle**: switch UI (role=switch) wired to `setSpendCapEnabled` store action; when disabled, hides cap inputs
- **Cap amount input**: `$` prefix + number input, step 0.5, min 0.5, inline validation error at < $0.50
- **Fallback model dropdown**: populated from `useModelStore.availableModels`, shows `ModelName · Tier` per model; defaults to cheapest (costTier === "light") when models load
- **Behavior description block**: explicit "graceful downgrade" language at 80% and 100% (no "hard stop" copy per 10-UI-SPEC copywriting contract)
- **Current session stats**: `$X.XX / $Y.YY` display with 4px progress bar, amber at ≥80%, red at ≥100%
- **Save button**: calls `setSpendCap(capUsd, fallbackModelId)` on store; 2s "Spend cap updated" success state

Agent-store extended: added `setSpendCapEnabled(enabled: boolean)` action to allow the toggle to disable without losing the configured cap amount.

### Task 2: SettingsOverlay Agent tab (`d6392cc`)

Updated `SettingsOverlay.tsx` to add a third "Agent" tab alongside existing Models and Memory tabs. `<SpendCapPanel />` renders as the Agent tab content. No regression to existing tabs.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing functionality] Extended agent-store with setSpendCapEnabled**
- **Found during:** Task 1
- **Issue:** `setSpendCap(capUsd, fallbackModelId)` hardcodes `enabled: true` — calling it cannot disable the cap. Plan's "toggle enables/disables" acceptance criterion would silently fail.
- **Fix:** Added `setSpendCapEnabled(enabled: boolean)` action to both `AgentState` interface and store implementation. The toggle calls this action; Save calls `setSpendCap` only when enabled.
- **Files modified:** `studio/src-ui/src/stores/agent-store.ts`
- **Commit:** `8d72c99`

**2. [Rule 3 - Blocked dep] IPC commands.setSpendCap not available**
- **Found during:** Task 1
- **Issue:** Plan specifies `commands.setSpendCap(capUsd, fallbackModel)` call on Save. The command is absent from `studio/src-ui/src/ipc/bindings.ts` on this wave base (plan 10-05 not yet merged to worktree).
- **Fix:** Save calls store only. IPC call site is stubbed with `// TODO(10-05): wire commands.setSpendCap once set_spend_cap IPC lands in 10-05.` comment. Store state is the source of truth in-session.
- **Files modified:** `studio/src-ui/src/components/settings/SpendCapPanel.tsx`
- **Commit:** `8d72c99`

## Known Stubs

| Stub | File | Line | Reason |
|------|------|------|--------|
| IPC setSpendCap not called | SpendCapPanel.tsx | ~128 | commands.setSpendCap not in bindings.ts (10-05 dep); TODO comment marks site |

## TypeScript Verification

All TypeScript errors in our files are identical pre-existing infrastructure errors present in every other component in the codebase (TS2307 react module, TS7006 implicit any from missing @types, TS7026 JSX intrinsics, TS2875 react/jsx-runtime). No new error codes introduced.

## Threat Flags

No new security surface introduced. SpendCapPanel is a configuration UI for user-controlled settings with no network calls in this wave (IPC stubbed). T-10-24 (user sets high cap) accepted per plan threat model.

## Self-Check: PASSED

- [x] `studio/src-ui/src/components/settings/SpendCapPanel.tsx` — FOUND
- [x] `studio/src-ui/src/components/settings/SettingsOverlay.tsx` — FOUND (modified)
- [x] `studio/src-ui/src/stores/agent-store.ts` — FOUND (modified)
- [x] Commit `8d72c99` — exists (Task 1)
- [x] Commit `d6392cc` — exists (Task 2)
- [x] No file deletions in commits
- [x] SUMMARY.md committed
