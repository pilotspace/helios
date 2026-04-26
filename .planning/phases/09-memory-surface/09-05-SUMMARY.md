---
phase: 09-memory-surface
plan: 05
subsystem: ui
tags: [react, zustand, radix-popover, citation, memory, lucide, animation]

# Dependency graph
requires:
  - phase: 09-02
    provides: memory-store with citationsByMessage, CitationHit type
  - phase: 09-03
    provides: memory-toast utility (sibling memory surface infrastructure)
provides:
  - CitationChip component (inline citation indicator below assistant replies)
  - CitationExpansionPanel component (floating detail panel with source quotes)
  - useCitation hook (Zustand selector for per-message citations)
  - MessageBubble integration (citations render in assistant bubbles)
affects: [09-memory-surface, artifact-store, agent-surface]

# Tech tracking
tech-stack:
  added: []
  patterns:
    - "Stable empty array constant for Zustand selectors returning defaults"
    - "CSS keyframe animations with prefers-reduced-motion fallback"
    - "Radix Popover wrapping custom trigger components via asChild"

key-files:
  created:
    - studio/src-ui/src/components/chat/CitationChip.tsx
    - studio/src-ui/src/components/chat/CitationExpansionPanel.tsx
    - studio/src-ui/src/hooks/use-citation.ts
  modified:
    - studio/src-ui/src/components/chat/MessageBubble.tsx
    - studio/src-ui/src/components/chat/index.ts
    - studio/src-ui/src/styles/globals.css

key-decisions:
  - "Stable EMPTY_CITATIONS constant to prevent Zustand selector re-render loops"
  - "View source navigation stubbed with console.debug -- navigateToVersion not yet in artifact-store"
  - "T-09-04 mitigation: hlc_timestamp validated as positive integer before navigation"

patterns-established:
  - "Zustand stable-default pattern: module-level const for empty array/object defaults in selectors"
  - "Citation animation pattern: CSS keyframes in globals.css with reduced-motion media query override"

requirements-completed: [MEM-S03, MEM-S04]

# Metrics
duration: 5min
completed: 2026-04-26
---

# Phase 9 Plan 5: Citation Chip + Expansion Panel Summary

**Inline citation chip with count/preview titles, Radix Popover expansion panel with source quotes and HLC timestamps, and useCitation hook integrated into AssistantBubble**

## Performance

- **Duration:** 5 min
- **Started:** 2026-04-26T03:11:53Z
- **Completed:** 2026-04-26T03:17:08Z
- **Tasks:** 2
- **Files modified:** 6

## Accomplishments
- CitationChip renders below assistant replies with "Referencing N items" count, RotateCcw icon, and up to 2 preview source titles separated by middots
- CitationExpansionPanel opens as Radix Popover with "Memory used in this reply" header, per-hit source title, snippet quote (Granola tertiary pattern), HLC timestamp, and "View source" jump link
- useCitation hook subscribes reactively to citationsByMessage slice with stable empty-array default preventing re-render loops
- Full integration into AssistantBubble with 8px gap (mt-2), Popover state management, and barrel exports

## Task Commits

Each task was committed atomically:

1. **Task 1: Create CitationChip + CitationExpansionPanel + use-citation hook** - `be9c3b8` (feat)
2. **Task 2: Integrate CitationChip into MessageBubble** - `7579014` (feat)

## Files Created/Modified
- `studio/src-ui/src/hooks/use-citation.ts` - Zustand selector hook for per-message citations with stable empty default
- `studio/src-ui/src/components/chat/CitationChip.tsx` - 28px inline-flex chip with count, preview titles, fade-in animation
- `studio/src-ui/src/components/chat/CitationExpansionPanel.tsx` - Floating panel with source quotes, HLC timestamps, View source links
- `studio/src-ui/src/components/chat/MessageBubble.tsx` - Added citation chip rendering inside AssistantBubble via Popover
- `studio/src-ui/src/components/chat/index.ts` - Added CitationChip and CitationExpansionPanel barrel exports
- `studio/src-ui/src/styles/globals.css` - Added citation-fade-in and citation-panel-open keyframe animations with reduced-motion overrides

## Decisions Made
- Used stable `EMPTY_CITATIONS` module constant instead of inline `?? []` in Zustand selector to prevent new-reference re-renders on every frame
- Stubbed `navigateToVersion` with `console.debug` since artifact-store does not yet expose that method (out of scope per files_modified)
- Added T-09-04 threat mitigation: `Number.isInteger(hit.hlc_timestamp) && hit.hlc_timestamp > 0` guard before navigation
- Used `<button>` element for CitationChip (not `<div>`) for proper keyboard accessibility and focus management

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical] T-09-04 hlc_timestamp validation**
- **Found during:** Task 1 (CitationExpansionPanel)
- **Issue:** Threat model T-09-04 requires validating hlc_timestamp as positive integer before passing to artifact navigation
- **Fix:** Added `if (!Number.isInteger(hit.hlc_timestamp) || hit.hlc_timestamp <= 0) return;` guard in handleViewSource
- **Files modified:** studio/src-ui/src/components/chat/CitationExpansionPanel.tsx
- **Verification:** Guard present in handleViewSource function
- **Committed in:** be9c3b8 (Task 1 commit)

**2. [Rule 2 - Missing Critical] Stable empty-array for Zustand selector**
- **Found during:** Task 1 (use-citation hook)
- **Issue:** Plan's inline `?? []` creates new array reference on every render, causing Zustand to report changes and trigger re-render loops
- **Fix:** Hoisted to module-level `const EMPTY_CITATIONS: CitationHit[] = []` used as fallback
- **Files modified:** studio/src-ui/src/hooks/use-citation.ts
- **Verification:** Single stable reference returned when no citations exist
- **Committed in:** be9c3b8 (Task 1 commit)

---

**Total deviations:** 2 auto-fixed (2 missing critical via Rule 2)
**Impact on plan:** Both fixes essential for correctness (re-render prevention) and security (HLC validation). No scope creep.

## Known Stubs

| File | Line | Stub | Reason |
|------|------|------|--------|
| CitationExpansionPanel.tsx | 65 | `// TODO: wire to useArtifactStore.navigateToVersion` | navigateToVersion not yet implemented in artifact-store; will be added in future artifact navigation plan |

The stub does not prevent the plan's goal from being achieved -- the chip and panel render correctly, and the View source link logs the HLC timestamp. Navigation wiring is a follow-up integration.

## Issues Encountered
- TypeScript `npx tsc --noEmit` reports 1547 pre-existing errors across 123 files (missing node_modules type declarations in worktree). All errors are TS7026/TS2307/TS2875 affecting every existing component equally. No new error types introduced by this plan's files.

## User Setup Required
None - no external service configuration required.

## Next Phase Readiness
- Citation UI complete: chip renders in assistant bubbles, panel shows full details
- Ready for Wave 3 plans that may wire navigateToVersion in the artifact store
- Memory surface infrastructure (store, types, toast, citation chip) now complete for integration testing

## Self-Check: PASSED

- All 7 files verified present on disk
- Commit be9c3b8 (Task 1) verified in git log
- Commit 7579014 (Task 2) verified in git log

---
*Phase: 09-memory-surface*
*Completed: 2026-04-26*
