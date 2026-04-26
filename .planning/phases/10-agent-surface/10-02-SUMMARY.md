---
phase: 10-agent-surface
plan: "02"
subsystem: studio-ui
tags: [zustand, types, tdd, agent-surface, state-management]
dependency_graph:
  requires: []
  provides:
    - types/agent.ts (all Phase 10 type contracts)
    - stores/agent-store.ts (useAgentStore Zustand store)
  affects:
    - All Phase 10 UI components consume these types and store
tech_stack:
  added: []
  patterns:
    - Zustand create() with Map for subagent state
    - Phase group state machine with overflow protection
    - PHASE_DISPLAY_MAP constant for phase name resolution
    - PERMISSION_MODE_CYCLE for ordered cycling
key_files:
  created:
    - studio/src-ui/src/types/agent.ts
    - studio/src-ui/src/stores/agent-store.ts
    - studio/src-ui/src/stores/__tests__/agent-store.test.ts
  modified:
    - studio/src-ui/src/stores/index.ts
decisions:
  - "Used Map<string, Subagent> for subagents (insertion-ordered, O(1) lookup)"
  - "contextWindowPercent derived from (inputTokens + outputTokens) / DEFAULT_MODEL_CONTEXT_LIMIT (200k)"
  - "Test 10 interpreted as status='error' auto-sets expanded=true (ToolCallEntry has no 'success' field)"
  - "T-10-04 overflow: drop oldest entries on overflow rather than reject new ones"
metrics:
  duration: "531s (~9 min)"
  completed: "2026-04-26T04:50:09Z"
  tasks_completed: 3
  tasks_total: 3
  tests_passed: 31
  tests_total: 31
---

# Phase 10 Plan 02: Agent Type Contracts + Agent-Store State Machine Summary

Zustand store with 31 TDD tests covering permission cycling, subagent lifecycle, phase-grouped tool calls, checkpoints, cost accumulation, approval queue, and spend cap thresholds -- all with T-10-04 overflow protection.

## Task Completion

| Task | Name | Type | Commit | Key Files |
|------|------|------|--------|-----------|
| 1 | Define types in types/agent.ts | feat | 65332d1 | studio/src-ui/src/types/agent.ts |
| 2 (RED) | Write failing tests for agent-store | test | fe76fc0 | studio/src-ui/src/stores/__tests__/agent-store.test.ts |
| 2 (GREEN) | Implement agent-store reducers | feat | beb1e71 | studio/src-ui/src/stores/agent-store.ts |
| 3 | Export useAgentStore from barrel | feat | db37f31 | studio/src-ui/src/stores/index.ts |

## TDD Gate Compliance

- RED gate: `test(10-02)` commit fe76fc0 -- tests fail at import (agent-store.ts missing)
- GREEN gate: `feat(10-02)` commit beb1e71 -- all 31 tests pass
- Gate sequence verified in git log: test commit before feat commit

## What Was Built

### types/agent.ts (284 lines)
All Phase 10 frontend type contracts:
- **PermissionMode** + PERMISSION_MODE_CYCLE (AGT-01)
- **Subagent** + SubagentStatus (AGT-04, AGT-05)
- **TodoItem**, **TodoState**, **ToolCallEntry**, **PhaseGroup**, **PhaseState** (AGT-06, AGT-14, AGT-16)
- **Checkpoint** (AGT-07, AGT-08)
- **CostState** (AGT-12)
- **ApprovalRequest**, **ApprovalTier**, **ApprovalDecision** (AGT-11)
- **SpendCapConfig** (AGT-13)
- **PHASE_DISPLAY_MAP** with 7 phase entries
- Constants: SUBAGENT_HUE_COUNT, CRITICAL_APPROVAL_DEADLINE_MS, DEFAULT_MODEL_CONTEXT_LIMIT, MAX_PHASE_GROUPS, MAX_TOOL_CALLS_PER_GROUP, SPEND_CAP_WARNING_THRESHOLD

### stores/agent-store.ts (387 lines)
Zustand store with all reducers:
- **Permission mode**: cyclePermissionMode, setPermissionMode
- **Agent running**: setAgentRunning
- **Subagents**: addSubagent (hue cycling mod 6), updateSubagent (auto completedAt), clearSubagents
- **Phase groups**: startPhase (PHASE_DISPLAY_MAP lookup), addToolCall (AGT-16 error auto-expand), updateToolCall, endPhase, getTodoItems
- **Checkpoints**: createCheckpoint, getCheckpoint, rewindTo
- **Cost**: updateCost (accumulative), resetCost, startCostTimer/stopCostTimer (1s interval), contextWindowPercent derivation
- **Approval queue**: enqueueApproval (CRITICAL auto-deadline), resolveApproval
- **Spend cap**: setSpendCap, isCapReached, isCapWarning (80% threshold)

### Overflow protection (T-10-04 mitigation)
- phaseGroups capped at 100 entries, oldest dropped on overflow
- toolCalls per group capped at 500, oldest dropped on overflow
- Both tested in dedicated overflow tests

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Functionality] Added T-10-04 overflow protection tests**
- **Found during:** Test writing (Task 2 RED)
- **Issue:** Plan threat model marks T-10-04 as `mitigate` but the 29 listed tests don't cover it
- **Fix:** Added 2 overflow tests (tests 30-31): phase groups at 100 cap, tool calls at 500 cap
- **Files modified:** agent-store.test.ts
- **Commit:** fe76fc0

**2. [Rule 2 - Missing Functionality] Test 10 interpretation: status='error' not 'success=false'**
- **Found during:** Task 2 RED design
- **Issue:** Plan says "addToolCall with success=false" but ToolCallEntry has no `success` field -- it has `status: "running" | "done" | "error"`
- **Fix:** Interpreted as "addToolCall with status='error' auto-sets expanded=true" per AGT-16 spec
- **Files modified:** agent-store.test.ts
- **Commit:** fe76fc0

## Decisions Made

1. **Map<string, Subagent> for subagents**: Provides O(1) lookup by ID and insertion-ordered iteration. Each mutation creates a new Map for Zustand re-render detection.

2. **contextWindowPercent formula**: `Math.round(((inputTokens + outputTokens) / DEFAULT_MODEL_CONTEXT_LIMIT) * 100)` where DEFAULT_MODEL_CONTEXT_LIMIT = 200,000 (Opus 4.7). Includes both input and output tokens since both consume context window.

3. **Overflow drop-oldest strategy**: When phase groups exceed 100 or tool calls exceed 500, oldest entries are dropped (slice from end). This preserves the most recent context which is most relevant for the user.

4. **Timer cleanup in tests**: beforeEach stops any running cost timer and resets state; afterEach also stops timer and restores mocks. Prevents leaked intervals between tests.

## Known Stubs

None -- all store actions are fully implemented with real logic. No placeholder data or TODO markers.

## Self-Check: PASSED

All 4 created/modified files verified on disk. All 4 commit hashes found in git log. TDD gate sequence verified: test(10-02) commit fe76fc0 precedes feat(10-02) commit beb1e71.
