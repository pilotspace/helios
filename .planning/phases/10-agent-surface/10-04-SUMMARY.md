---
phase: 10-agent-surface
plan: 04
subsystem: studio-ui
tags: [event-stream, agent-store, zustand, wiring, permission-mode]
dependency_graph:
  requires:
    - 10-01 (StudioEvent Rust variants + TS bindings)
    - 10-02 (agent-store actions + type contracts)
  provides:
    - Event stream -> agent-store wiring for all Phase 10 variants
    - permissionMode field in session-store
  affects:
    - All Phase 10 UI components that read from agent-store
    - Keyboard shortcut handler for Shift+Tab permission cycling
tech_stack:
  added: []
  patterns:
    - Cross-store event dispatch (useEventStream -> useAgentStore)
    - Sonner toast tiered alerts (warning at 80%, error at 100%)
key_files:
  created:
    - studio/src-ui/src/hooks/__tests__/use-event-stream-agent.test.ts
  modified:
    - studio/src-ui/src/hooks/use-event-stream.ts
    - studio/src-ui/src/stores/session-store.ts
    - studio/src-ui/src/ipc/bindings.ts
decisions:
  - "hueIndex from subagent_spawned event is ignored; store assigns via cycling counter"
  - "tool_dispatch/tool_result use activePhaseGroupId with null guard (silent skip if no active phase)"
  - "approval_request tier field cast to ApprovalTier; store auto-sets deadline for critical tier"
  - "permissionMode lives in session-store (per-session context), not agent-store"
metrics:
  duration: ~10min
  completed: 2026-04-26
  tasks_completed: 2
  tasks_total: 2
  tests_added: 11
  tests_passing: 11
---

# Phase 10 Plan 04: Event Stream Wiring Summary

Wire all Phase 10 StudioEvent variants through handleEvent into agent-store, add permissionMode to session-store.

## One-liner

Cross-store event dispatch bridging 10 new StudioEvent variants (cost, phases, tools, subagents, checkpoints, approvals, spend cap) from Tauri IPC channel to Zustand agent-store, plus session-scoped permissionMode cycling.

## Task Results

### Task 1: Wire event handlers for all Phase 10 StudioEvent variants (TDD)

**Status:** Complete
**Commits:** `4b30ab8` (RED), `78fa200` (GREEN)

Updated `handleEvent` in `use-event-stream.ts` to dispatch:

| Event | Store Action | Notes |
|-------|-------------|-------|
| `cost_update` | `updateCost({inputTokens, outputTokens, costUsd, steps})` | Snake_case to camelCase mapping |
| `phase_start` | `startPhase(phase)` + `setAgentRunning(true)` | Starts phase group + marks agent active |
| `phase_complete` | `endPhase(activePhaseGroupId, success)` | Null guard on activePhaseGroupId |
| `tool_dispatch` | `addToolCall(phaseId, {callId, toolName, inputPreview, status:"running"})` | Routes to active phase group |
| `tool_result` | `updateToolCall(phaseId, callId, {status, summary})` | Maps `success:bool` to `"done"/"error"` |
| `subagent_spawned` | `addSubagent({id, name, promptPreview})` | Store assigns hueIndex, not event |
| `checkpoint_created` | `createCheckpoint(turnIndex, messageIds, artifactVersionIds)` | Per-turn rewind support |
| `approval_request` | `enqueueApproval({requestId, toolName, tier, description, createdAt})` | Tier cast to ApprovalTier; store handles deadline |
| `spend_cap_warning` | `toast.warning` at >=80%, `toast.error` at >=100% | Error toast has `duration: Infinity` |
| `assistant_message` | `setAgentRunning(false)` | Added after existing stopStreaming+stopTimer |

11 tests written and passing. 12 existing event stream tests still pass.

### Task 2: Add permissionMode to session-store

**Status:** Complete
**Commit:** `658add9`

Added to `SessionState` interface and store implementation:
- `permissionMode: PermissionMode` (initial: `"normal"`)
- `cyclePermissionMode()`: `normal -> plan -> accept-edits -> normal`
- `setPermissionMode(mode)`: direct setter
- `clearSessions()` resets permissionMode to `"normal"`

Imported `PermissionMode` type and `PERMISSION_MODE_CYCLE` from `types/agent`.

29 of 30 existing session-store tests pass; 1 pre-existing time-based flake (getGroupedSessions uses hardcoded 2026-04-25 fixtures, now in "yesterday" bucket).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Hand-mirrored missing StudioEvent TS binding variants**
- **Found during:** Task 1 setup
- **Issue:** The TypeScript bindings file (`ipc/bindings.ts`) was missing `subagent_spawned`, `checkpoint_created`, and `spend_cap_warning` variants. The Rust enum has them (from 10-01), but the Specta regeneration apparently did not complete in the worktree context.
- **Fix:** Manually appended the 3 variant types to the StudioEvent union in bindings.ts, matching the snake_case shape from the Rust enum in `events/mod.rs`.
- **Files modified:** `studio/src-ui/src/ipc/bindings.ts`
- **Commit:** `4b30ab8`

**2. [Rule 2 - Critical Functionality] Adapted action signatures to match real store**
- **Found during:** Task 1 implementation
- **Issue:** Plan's `<interfaces>` block quoted stale signatures for `addSubagent` (included hueIndex), `addToolCall` (missing phaseId and status), `updateToolCall` (missing phaseId, used success instead of status), and `enqueueApproval` (included deadlineAt).
- **Fix:** Used actual store signatures from `agent-store.ts` read at plan start. Key differences: store assigns hueIndex internally, addToolCall/updateToolCall require phaseId, tool_result success maps to status "done"/"error", enqueueApproval auto-sets deadline for critical tier.
- **Files modified:** `studio/src-ui/src/hooks/use-event-stream.ts`
- **Commit:** `78fa200`

## TDD Gate Compliance

- RED commit (`4b30ab8`): `test(10-04)` - 11 failing tests
- GREEN commit (`78fa200`): `feat(10-04)` - 11 passing tests
- Gate sequence: RED -> GREEN verified in git log

## Known Stubs

None. All event handlers are fully wired to real agent-store actions.

## Threat Flags

None. No new network endpoints, auth paths, or trust boundary changes introduced. All event handling is frontend-local store dispatch.
