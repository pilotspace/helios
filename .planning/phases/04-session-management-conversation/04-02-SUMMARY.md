---
phase: 04-session-management-conversation
plan: 02
subsystem: studio-ui
tags: [branch-model, conversation, zustand, tdd]
dependency_graph:
  requires: []
  provides: [editMessage, regenerateMessage, switchBranch, getBranchInfo, activeBranches]
  affects: [04-03, 04-04]
tech_stack:
  added: []
  patterns: [getSiblingIds-helper, activeBranches-record, flat-array-branch-model]
key_files:
  created: []
  modified:
    - studio/src-ui/src/types/chat.ts
    - studio/src-ui/src/stores/message-store.ts
    - studio/src-ui/src/stores/__tests__/message-store.test.ts
decisions:
  - "Flat array with parentId + siblingIds (Option A) for branch model -- messages store holds all branches, activeBranches tracks visible sibling per branch point"
  - "getSiblingIds helper function for type-safe access across Message union (SystemMessage has no siblingIds)"
  - "switchBranch updates activeBranches mapping only, no array reordering -- components filter by activeBranches"
metrics:
  duration: 407s
  completed: 2026-04-25T12:57:24Z
  tasks_completed: 2
  tasks_total: 2
  tests_added: 17
  tests_total: 27
  files_modified: 3
---

# Phase 4 Plan 02: Branch Model for Edit-to-Branch and Regenerate Summary

Flat-array branch model with parentId/siblingIds on UserMessage and AssistantMessage, plus editMessage/regenerateMessage/switchBranch/getBranchInfo store actions for non-destructive conversation branching (CHAT-08, CHAT-10).

## Task Execution

### Task 1: RED -- Failing tests for branch operations
**Commit:** `ce33812` -- `test(04-02): add failing tests for branch model operations`
**Files:** `studio/src-ui/src/stores/__tests__/message-store.test.ts`
**Result:** 17 new test cases across 5 describe blocks. 10 existing tests PASS, 16 new tests FAIL (1 backward-compat meta-test passes). RED gate confirmed.

### Task 2: GREEN -- Implement branch model in types and store
**Commit:** `d59d955` -- `feat(04-02): implement branch model for edit-to-branch and regenerate`
**Files:** `studio/src-ui/src/types/chat.ts`, `studio/src-ui/src/stores/message-store.ts`
**Result:** All 27 tests pass (10 existing + 17 new). TypeScript compiles cleanly.

## Implementation Details

### Type Extensions (chat.ts)
- `UserMessage.parentId?: string` -- branch context parent
- `UserMessage.siblingIds?: string[]` -- sibling tracking
- `AssistantMessage.parentId?: string` -- branch context parent
- `AssistantMessage.siblingIds?: string[]` -- sibling tracking
- Both fields OPTIONAL for backward compatibility with Phase 3 messages
- `SystemMessage` unchanged (no branching on system messages)

### Store Actions (message-store.ts)
- `addUserMessage` / `addAssistantMessage` -- now initialize `siblingIds: [id]`
- `editMessage(messageId, newContent)` -- creates sibling UserMessage, updates siblingIds, truncates messages after edit point, returns new id (or "" on invalid)
- `regenerateMessage(messageId)` -- creates sibling AssistantMessage with streaming status, updates siblingIds, returns new id (or "" on non-assistant)
- `switchBranch(messageId, targetSiblingId)` -- updates `activeBranches` mapping, no-op if invalid sibling
- `getBranchInfo(messageId)` -- returns `{ current, total, siblingIds }` with 1-based index
- `activeBranches: Record<string, string>` -- tracks which sibling is visible per branch point
- `clearMessages` -- resets `activeBranches: {}`
- `getSiblingIds(msg)` -- helper for type-safe access across Message union

### Threat Mitigations
- T-04-04: `editMessage` validates messageId exists before creating sibling
- T-04-05: `switchBranch` validates targetSiblingId is in siblingIds before mapping
- T-04-06: `regenerateMessage` validates messageId exists and is assistant role

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] TypeScript union type error on siblingIds access**
- **Found during:** Task 2
- **Issue:** `msg.siblingIds` access on `Message` type caused TS2339 because `SystemMessage` has no `siblingIds` field. Three call sites in `editMessage`, `switchBranch`, and `getBranchInfo`.
- **Fix:** Added `getSiblingIds(msg: Message)` helper that narrows the union and provides `[msg.id]` fallback for SystemMessage.
- **Files modified:** `studio/src-ui/src/stores/message-store.ts`
- **Commit:** `d59d955`

## Decisions Made

1. **Flat array branch model (Option A)**: Messages store holds ALL branches in a single array. `activeBranches: Record<string, string>` tracks which sibling is visible at each branch point. Components filter by this mapping. No array reordering on switchBranch.
2. **getSiblingIds helper**: Type-safe accessor for siblingIds across the `Message` discriminated union. Returns `[msg.id]` for SystemMessage (which doesn't support branching).
3. **switchBranch is activeBranches-only**: No messages array mutation -- only updates the mapping. This avoids O(n) array operations and keeps the data model simple for downstream component rendering.

## TDD Gate Compliance

- RED gate: `ce33812` (`test(04-02): ...`) -- 17 failing tests confirmed
- GREEN gate: `d59d955` (`feat(04-02): ...`) -- all 27 tests pass
- No REFACTOR gate needed (implementation is clean, no post-green cleanup required)

## Known Stubs

None -- all store actions are fully implemented and tested.

## Self-Check: PASSED

- [x] types/chat.ts exists with parentId? and siblingIds? on UserMessage and AssistantMessage
- [x] stores/message-store.ts exists with editMessage, regenerateMessage, switchBranch, getBranchInfo
- [x] stores/__tests__/message-store.test.ts exists with 27 tests (10 existing + 17 new)
- [x] Commit ce33812 (Task 1 RED) exists in git history
- [x] Commit d59d955 (Task 2 GREEN) exists in git history
- [x] 04-02-SUMMARY.md exists in .planning/phases/04-session-management-conversation/
