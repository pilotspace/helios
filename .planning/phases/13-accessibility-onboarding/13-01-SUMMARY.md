---
phase: 13-accessibility-onboarding
plan: "01"
subsystem: ui
tags: [accessibility, a11y, react-hook, tailwind, lucide-react, axe-core, colorblind-safety, aria, reduced-motion, tdd]

requires:
  - phase: 12-settings-system
    provides: "UI codebase with shadcn/ui, Tailwind v4, Lucide React icons available"

provides:
  - "useReducedMotion() hook: reads window.matchMedia prefers-reduced-motion, updates on change"
  - "StateIndicator component: 8-state colorblind-safe indicator (icon + color + ARIA)"
  - "checkA11y() test helper: axe-core wrapper that throws on violations, used by downstream plans"

affects:
  - "13-02 (keyboard navigation): can use checkA11y helper for a11y regression tests"
  - "13-03 (screen reader labels): StateIndicator available for MCP server status columns"
  - "13-04 (onboarding): useReducedMotion available for chip entrance animations"
  - "13-05 (auto-updater): useReducedMotion available for toast slide-in animation"

tech-stack:
  added:
    - "axe-core 4.11.3 (devDependency)"
  patterns:
    - "matchMedia hook pattern: useState from mq.matches + useEffect with addEventListener/removeEventListener cleanup"
    - "colorblind-safe indicator pattern: role=img on wrapper + aria-hidden on SVG + state-keyed icon+color map"
    - "axe test helper: wrap axe-core run() with color-contrast disabled for jsdom compatibility"

key-files:
  created:
    - "studio/src-ui/src/hooks/use-reduced-motion.ts"
    - "studio/src-ui/src/hooks/use-reduced-motion.test.ts"
    - "studio/src-ui/src/components/ui/state-indicator.tsx"
    - "studio/src-ui/src/components/ui/state-indicator.test.tsx"
    - "studio/src-ui/src/lib/a11y/axe.ts"
    - "studio/src-ui/src/lib/a11y/axe.test.ts"
  modified:
    - "studio/src-ui/package.json (added axe-core devDependency)"
    - "pnpm-lock.yaml"

key-decisions:
  - "color-contrast axe rule disabled in checkA11y: jsdom has no layout engine so computed styles are always empty, causing false positives on every colored element"
  - "role=img on StateIndicator wrapper (not the SVG): allows aria-label to be read by screen readers while aria-hidden suppresses the redundant SVG role"
  - "connected state uses fill=currentColor on Circle icon to render as solid dot, differentiating it from the outlined Circle used in pending state (Clock)"
  - "worktree reset to 45ac889: worktree branch was at 0899ed5 (pre-studio), required git reset --hard to pull in studio directory before implementation"

patterns-established:
  - "StateIndicator pattern: encode state via BOTH icon shape AND color, never color alone (SET-09)"
  - "axe test helper pattern: checkA11y(container) throws on violations, returns empty array on success"
  - "matchMedia hook pattern: useState(mq.matches) + useEffect(addEventListener + cleanup) for live updates"

requirements-completed:
  - SET-08
  - SET-09

duration: 35min
completed: 2026-04-26
---

# Phase 13 Plan 01: Accessibility Primitives Summary

**useReducedMotion hook + 8-state colorblind-safe StateIndicator (icon + color + ARIA) + axe-core checkA11y test helper — 29/29 tests green.**

## Performance

- **Duration:** ~35 min
- **Started:** 2026-04-26T10:00Z
- **Completed:** 2026-04-26T10:35Z
- **Tasks:** 2/2 (RED + GREEN TDD cycle)
- **Files modified:** 6 created + 2 modified (package.json, pnpm-lock.yaml)

## Accomplishments

### useReducedMotion Hook (`studio/src-ui/src/hooks/use-reduced-motion.ts`)

- Reads `window.matchMedia("(prefers-reduced-motion: reduce)").matches` on init
- Subscribes to `"change"` events via `addEventListener` for live updates
- Removes listener on unmount via `useEffect` cleanup — no memory leak
- SSR-safe: returns `false` when `window` is undefined
- 5 unit tests: matches true, matches false, change event to true, change event to false, unmount cleanup

### StateIndicator Component (`studio/src-ui/src/components/ui/state-indicator.tsx`)

8 state variants with unique icon + color combinations per SET-09 colorblind safety contract:

| State | Icon | Color |
|-------|------|-------|
| success | CheckCircle | `#5FB580` sage green |
| warning | AlertTriangle | `#E0B050` amber |
| error | XCircle | `#D96565` muted red |
| running | Loader2 + animate-spin | `var(--color-accent)` orange |
| disabled | Lock | `var(--color-fg-tertiary)` gray |
| connected | Circle (filled) | `#5FB580` sage green |
| failed | CircleX | `#D96565` muted red |
| pending | Clock | `#E0B050` amber |

ARIA compliance:
- Wrapper carries `role="img"` and `aria-label` built from state name + optional description
- Pattern: `"Connected: key connected"` (with description) or `"Connected"` (without)
- SVG icon has `aria-hidden="true"` — screen readers read only the wrapper label
- Running state spin suppressed when `useReducedMotion()` returns true (SET-08)
- Size prop: sm=12, md=16 (default), lg=20 — passed as Lucide `size` prop

22 tests across: aria-label for all 8 states (±description), icon aria-hidden, size prop (sm/md/lg), axe audit per state variant.

### axe-core Scaffold (`studio/src-ui/src/lib/a11y/axe.ts`)

- `checkA11y(container: HTMLElement): Promise<Result[]>` throws on violations, returns `[]` on success
- `color-contrast` rule disabled (jsdom cannot compute styles — documented deviation below)
- 2 unit tests: valid landmark fragment passes, button-without-name throws with violation message

## TDD Gate Compliance

| Gate | Commit | Status |
|------|--------|--------|
| RED | `4e355ee` `test(a11y): add failing tests for useReducedMotion + StateIndicator + axe scaffold` | PASS — all 3 files failed with import error |
| GREEN | `ceb1c8c` `feat(a11y): implement useReducedMotion + StateIndicator + axe scaffold` | PASS — 29/29 tests pass |
| REFACTOR | n/a | Not needed — code was clean on first pass |

## Decisions Made

1. **color-contrast rule disabled in checkA11y**: jsdom has no layout engine so `getComputedStyle()` always returns empty strings. axe-core's color-contrast rule would false-positive on every colored element. Disabled for jsdom tests; color contrast must be verified via Playwright/real-browser integration tests or manual Stark/DevTools audit.

2. **`role="img"` on wrapper, not SVG**: placing `aria-label` on the `<span>` wrapper with `role="img"` and `aria-hidden="true"` on the SVG allows screen readers to announce the combined state description once, without double-reading the icon.

3. **`Circle` with `fill="currentColor"` for "connected" state**: differentiates the filled solid-circle connected indicator from other circle-based icons (CircleX for failed). Without fill, Circle renders as an outlined circle and looks nearly identical to CircleX in low-contrast situations.

4. **Worktree reset to 45ac889**: worktree branch `worktree-agent-a7c055b7c192169e4` was branched from `0899ed5` (pre-studio). Per `<worktree_branch_check>` instruction, reset `--hard` to `45ac889` to bring in the `studio/` directory before any implementation.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Worktree reset to include studio directory**
- **Found during:** Pre-execution branch check
- **Issue:** Worktree branch `worktree-agent-a7c055b7c192169e4` was at commit `0899ed5` which predates `studio/` directory being added to the repo. All target files are in `studio/src-ui/`.
- **Fix:** `git reset --hard 45ac889` (the expected base commit passed in `<worktree_branch_check>`) to bring in studio directory
- **Files modified:** Entire studio directory materialized in worktree
- **Committed in:** Part of reset — not a separate commit

**2. [Rule 2 - Missing Critical] Disabled color-contrast in checkA11y**
- **Found during:** Task 2 (GREEN implementation)
- **Issue:** Plan's checkA11y specification did not mention the color-contrast limitation. Without disabling it, every StateIndicator axe test would throw false violations in jsdom.
- **Fix:** Added `rules: { "color-contrast": { enabled: false } }` to axeRun options; documented in JSDoc comment.
- **Files modified:** `studio/src-ui/src/lib/a11y/axe.ts`
- **Committed in:** `ceb1c8c` (GREEN commit)

**Total deviations:** 2 auto-fixed (1 blocking, 1 missing critical for correctness)
**Impact on plan:** Both were necessary for the plan to succeed. No scope creep.

## Known Stubs

None. All 3 files are fully wired implementations, not stubs.

## Threat Flags

None. No new network endpoints, auth paths, file access patterns, or schema changes introduced. axe-core is a devDependency — not in the production bundle.

## Self-Check: PASSED

- FOUND: `studio/src-ui/src/hooks/use-reduced-motion.ts`
- FOUND: `studio/src-ui/src/components/ui/state-indicator.tsx`
- FOUND: `studio/src-ui/src/lib/a11y/axe.ts`
- FOUND: `studio/src-ui/src/hooks/use-reduced-motion.test.ts`
- FOUND: `studio/src-ui/src/components/ui/state-indicator.test.tsx`
- FOUND: `studio/src-ui/src/lib/a11y/axe.test.ts`
- FOUND: commit `4e355ee` (RED gate)
- FOUND: commit `ceb1c8c` (GREEN gate)
- Exports verified: `useReducedMotion`, `StateIndicator`, `StateIndicatorProps`, `checkA11y`
- TypeScript: 0 errors in new files (6 pre-existing errors in unrelated files)
- Tests: 29/29 passing in target test files
