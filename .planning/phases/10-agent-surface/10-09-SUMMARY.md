---
phase: 10-agent-surface
plan: 09
subsystem: ui
tags: [react, zustand, tanstack-virtual, lucide-react, tailwind, agent-surface]

# Dependency graph
requires:
  - phase: 10-02
    provides: agent-store with phaseGroups, agentRunning, ToolCallEntry types
  - phase: 10-07
    provides: Shell layout with TodoPanel slot comment, ArtifactPane paneVisible integration

provides:
  - TodoPanel component (right-rail, 280px/32px-icon-rail, AGT-06)
  - TodoItem component (task row with state icon + expandable trace)
  - Shell integration showing TodoPanel between ChatPane and ArtifactPane

affects: [10-10, 10-11, 10-12]

# Tech tracking
tech-stack:
  added: ["@tanstack/react-virtual (already in package.json, now actively used for T-10-18)"]
  patterns:
    - "T-10-18 virtualization: @tanstack/react-virtual activates above 50 total tool-call items"
    - "Flat row list (header/item union type) for mixed virtualizer rendering"
    - "collapsed prop drives 280px↔32px icon-rail switch based on paneVisible from artifact-store"
    - "localStorage key namespace: helios.todoPanel.coachingDismissed (consistent with helios.* namespace)"

key-files:
  created:
    - studio/src-ui/src/components/agent/TodoPanel.tsx
    - studio/src-ui/src/components/agent/TodoItem.tsx
  modified:
    - studio/src-ui/src/components/layout/Shell.tsx

key-decisions:
  - "Empty state reachable during agent warmup window (agentRunning=true, phaseGroups.length===0) — copy 'No active agent' is intentional dead-code for non-running state and visible warmup fallback"
  - "T-10-18 mitigation: virtual rendering threshold at 50 items (not 500 cap) for smooth UX, no new lib needed — @tanstack/react-virtual already installed"
  - "coaching toast auto-dismissed by phaseGroups.length>0 change (first task state change triggers dismiss per spec)"

patterns-established:
  - "Row union type (HeaderRow | ItemRow) enables single virtualizer over mixed header/item list"
  - "collapsed prop pattern: consumer passes paneVisible from artifact-store; panel switches modes internally"

requirements-completed: [AGT-06]

# Metrics
duration: 25min
completed: 2026-04-26
---

# Phase 10 Plan 09: Todo-List Right-Rail Panel Summary

**Right-rail TodoPanel with 4-state colorblind-safe icons, @tanstack/react-virtual overflow protection, and Shell integration between ChatPane and ArtifactPane**

## Performance

- **Duration:** ~25 min
- **Started:** 2026-04-26T00:00:00Z
- **Completed:** 2026-04-26T00:25:00Z
- **Tasks:** 2
- **Files modified:** 3

## Accomplishments

- TodoPanel renders PhaseGroups as section headers and ToolCallEntries as TodoItem rows, with 280px full panel / 32px icon-rail based on artifact pane visibility
- TodoItem provides 4 states with distinct shape+color+icon encoding (SET-09 colorblind safety): pending (Circle outline), in-progress (Loader2 spinning), complete (CheckCircle2 green), error (XCircle red + auto-expand)
- T-10-18 mitigation implemented: @tanstack/react-virtual activates for >50 tool-call items across all phase groups, preventing render-blocking on large agent runs
- Shell wired: showTodoPanel = agentRunning || hasPhaseGroups; collapsed={paneVisible} collapses panel to 32px icon-rail when artifact pane opens

## Task Commits

Each task was committed atomically:

1. **Task 1: Create TodoPanel and TodoItem components** - `8a14c5f` (feat)
2. **Task 2: Integrate TodoPanel into Shell layout** - `0137736` (feat)

## Files Created/Modified

- `studio/src-ui/src/components/agent/TodoPanel.tsx` — Right-rail panel driven by agent-store; 280px/32px modes; empty state; coaching toast; virtual/static rendering
- `studio/src-ui/src/components/agent/TodoItem.tsx` — Task row with StateIcon (shape+color), expandable trace in Geist Mono 11px, ARIA listitem
- `studio/src-ui/src/components/layout/Shell.tsx` — Added TodoPanel import, useAgentStore selectors, showTodoPanel gate, collapsed prop wiring

## Decisions Made

1. **Empty state reachability**: The showTodoPanel gate (agentRunning || hasPhaseGroups) means the literal empty-state copy ("No active agent...") is technically visible only during the agent warmup window (agentRunning=true, phaseGroups still empty). This is intentional — the copy is also appropriate as a default state before first run, and the panel is hidden when neither condition is true (no idle-screen clutter). Documented in component.

2. **T-10-18 virtualization threshold**: Set to 50 items (not the 500 cap from T-10-04). The 500 cap prevents store overflow; the 50 threshold triggers virtual rendering for UI smoothness. @tanstack/react-virtual was already in package.json — no new dependency added.

3. **Coaching toast dismiss trigger**: Auto-dismissed when phaseGroups.length > 0 (first task state change), matching the spec "auto-dismisses after 8 seconds or on first task state change."

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] T-10-18 threat mitigation: virtual rendering**
- **Found during:** Task 1 (TodoPanel creation)
- **Issue:** Threat model T-10-18 mandates "TodoPanel uses virtualized list if >50 items" — this was in the threat register as a mitigate disposition, making it a correctness requirement per deviation Rule 2.
- **Fix:** Implemented dual render path in TodoPanel: StaticRows (ScrollArea) for ≤50 items; VirtualRows (@tanstack/react-virtual) for >50 items. Flat Row union type (HeaderRow|ItemRow) enables single virtualizer pass over mixed content.
- **Files modified:** studio/src-ui/src/components/agent/TodoPanel.tsx
- **Verification:** Code path present; @tanstack/react-virtual confirmed in package.json
- **Committed in:** 8a14c5f (Task 1 commit)

---

**Total deviations:** 1 auto-fixed (1 missing critical/T-10-18 threat mitigation)
**Impact on plan:** Necessary for correctness (DoS protection). No scope creep.

## Issues Encountered

- **Worktree branch mismatch**: Worktree was on `0899ed5` (old branch without studio/ directory) but orchestrator target was `7976bff`. Applied `git reset --hard 7976bff` per worktree_branch_check protocol before proceeding.
- **Pre-existing TypeScript errors**: Project has 2125+ pre-existing TS errors (missing `react`, `lucide-react`, `@tanstack/react-virtual` type declarations — same errors in every component like KillSwitch.tsx). New files add 2 additional module errors at the same level. This is an infrastructure-level tsconfig issue not introduced by this plan.

## Threat Surface Scan

No new trust boundaries introduced. TodoPanel reads from agent-store (already established in plan 10-02). No new network endpoints, auth paths, or file access patterns.

## Known Stubs

None — TodoPanel is fully wired to agent-store phaseGroups and renders real data.

## Next Phase Readiness

- TodoPanel and TodoItem are ready for consumption by plan 10-10 (permission cascade) and 10-11 (rewind)
- Shell slot is filled; future plans can add more right-rail components following the same collapsed prop pattern
- T-10-18 overflow protection in place from day one

---
*Phase: 10-agent-surface*
*Completed: 2026-04-26*

## Self-Check: PASSED

| Item | Status |
|------|--------|
| TodoPanel.tsx created | FOUND |
| TodoItem.tsx created | FOUND |
| 10-09-SUMMARY.md created | FOUND |
| Task 1 commit 8a14c5f | FOUND |
| Task 2 commit 0137736 | FOUND |
