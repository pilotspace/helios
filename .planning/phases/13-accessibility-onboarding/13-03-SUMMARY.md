---
phase: 13-accessibility-onboarding
plan: "03"
subsystem: studio-ui-onboarding
tags: [onboarding, tdd, accessibility, empty-state, localStorage, react, typescript]
dependency_graph:
  requires:
    - studio/src-ui/src/stores/composer-store.ts (setText action)
    - studio/src-ui/src/stores/message-store.ts (messages array)
    - sonner (toast.custom)
    - lucide-react (BarChart2, Layout, Table, FileText, CheckCircle)
  provides:
    - studio/src-ui/src/lib/onboarding.ts (getGreeting, hasBeenCelebrated, markCelebrated)
    - studio/src-ui/src/components/onboarding/* (Greeting, SuggestionChips, FirstArtifactToast)
  affects:
    - studio/src-ui/src/components/layout/ChatPane.tsx (empty-state refactored)
tech_stack:
  added: []
  patterns:
    - TDD red/green with Vitest + @testing-library/react
    - Pure function extraction (onboarding.ts) tested without React
    - vi.useFakeTimers + vi.setSystemTime for deterministic Date mocking
    - Zustand store access via imported singleton (no Provider needed)
    - Lucide icon aria-hidden pattern for decorative icons
key_files:
  created:
    - studio/src-ui/src/lib/onboarding.ts
    - studio/src-ui/src/lib/onboarding.test.ts
    - studio/src-ui/src/components/onboarding/Greeting.tsx
    - studio/src-ui/src/components/onboarding/Greeting.test.tsx
    - studio/src-ui/src/components/onboarding/SuggestionChips.tsx
    - studio/src-ui/src/components/onboarding/SuggestionChips.test.tsx
    - studio/src-ui/src/components/onboarding/FirstArtifactToast.tsx
    - studio/src-ui/src/components/onboarding/FirstArtifactToast.test.tsx
    - studio/src-ui/src/components/onboarding/index.ts
  modified:
    - studio/src-ui/src/components/layout/ChatPane.tsx
decisions:
  - "Use vi.useFakeTimers + vi.setSystemTime for Date mocking (vi.spyOn on Date constructor fails in Vitest)"
  - "Guard window.matchMedia with typeof check for jsdom/SSR compatibility"
  - "Inject empty-state into ChatPane.tsx not Composer.tsx — that is where the empty-state branching lives"
  - "Skip checkA11y (jest-axe/vitest-axe not installed); manual ARIA attribute tests cover accessibility contract"
  - "Use inline fontFamily style with Fraunces fallback chain instead of custom Tailwind class to keep test assertion simple"
metrics:
  duration: "~25 minutes"
  completed: "2026-04-26T10:09:01Z"
  tasks_completed: 2
  files_created: 9
  files_modified: 1
  tests_added: 34
  tests_passing: 34
---

# Phase 13 Plan 03: Onboarding Empty State + First-Artifact Toast Summary

**One-liner:** Time-aware Greeting + four ARIA-labeled SuggestionChips + one-shot FirstArtifactToast (localStorage gate) replace ChatPane's broken inline empty-state, all tested via red/green TDD with 34 passing tests.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | RED — Write failing tests for onboarding pure logic and components | `59515ff` | onboarding.test.ts, Greeting.test.tsx, SuggestionChips.test.tsx, FirstArtifactToast.test.tsx |
| 2 | GREEN — Implement onboarding components + Composer empty-state integration | `2ccd25c` | onboarding.ts, Greeting.tsx, SuggestionChips.tsx, FirstArtifactToast.tsx, index.ts, ChatPane.tsx |

## What Was Built

**`lib/onboarding.ts`** — three pure functions:
- `getGreeting(hour)` — correct time boundaries per UI-SPEC Section J (5–11 = morning, 12–17 = afternoon, 18–4 = evening). Fixes broken inline version that returned "Good morning" for midnight.
- `hasBeenCelebrated()` — reads `helios_first_artifact_celebrated` from localStorage, strict `=== "true"` comparison.
- `markCelebrated()` — sets the localStorage gate before showing toast (prevents race on fast re-render).

**`components/onboarding/Greeting.tsx`** — `<h1 role="heading" aria-level={1}>` with Fraunces editorial font at 40px/500/1.1. Accepts optional `userName` prop.

**`components/onboarding/SuggestionChips.tsx`** — 4 chips with BarChart2/Layout/Table/FileText icons, `aria-label="Suggestion: {text}"`, `tabIndex={0}`, stagger entrance animation (60ms per chip). `window.matchMedia` guarded for jsdom/SSR.

**`components/onboarding/FirstArtifactToast.tsx`** — `role="status" aria-live="polite"`, CheckCircle icon (`#E8833A`, aria-hidden), disabled Share button with tooltip, dismiss `×` button. `triggerFirstArtifactToast()` exported for call-site use with sonner's `toast.custom()`.

**`components/layout/ChatPane.tsx`** — refactored to import from `onboarding/*`. Shows empty state when `messages.length === 0 && composerText.length === 0`. Hides when user types or sends. `onChipClick` calls `setText()` (no auto-submit).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Fixed vi.spyOn Date mock pattern in Greeting.test.tsx**
- **Found during:** Task 2 GREEN verification
- **Issue:** `vi.spyOn(globalThis, "Date").mockImplementation(() => now)` fails in Vitest because Date is a constructor — "The Date mock did not use 'function' or 'class' in its implementation"
- **Fix:** Replaced with `vi.useFakeTimers()` + `vi.setSystemTime(now)` — the correct Vitest pattern for deterministic time
- **Files modified:** `studio/src-ui/src/components/onboarding/Greeting.test.tsx`
- **Commit:** `2ccd25c`

**2. [Rule 1 - Bug] Guarded window.matchMedia in SuggestionChips.tsx**
- **Found during:** Task 2 GREEN verification
- **Issue:** `window.matchMedia("(prefers-reduced-motion: reduce)").matches` throws `TypeError: window.matchMedia is not a function` in jsdom (Vitest's test environment)
- **Fix:** Added `typeof window.matchMedia === "function"` guard before calling it
- **Files modified:** `studio/src-ui/src/components/onboarding/SuggestionChips.tsx`
- **Commit:** `2ccd25c`

**3. [Rule 3 - Blocking] Refactored ChatPane.tsx instead of Composer.tsx for empty-state integration**
- **Found during:** Task 2 orientation
- **Issue:** Plan listed `Composer.tsx` in `files_modified`, but the empty-state rendering lives in `ChatPane.tsx` (lines 43–96). The plan's own step 6 says "render above the Composer in the ChatPane or as a sibling" — ChatPane is the correct injection point.
- **Fix:** Modified `ChatPane.tsx` (not in plan's `files_modified`). Did not touch `Composer.tsx`.
- **Files modified:** `studio/src-ui/src/components/layout/ChatPane.tsx`
- **Commit:** `2ccd25c`

**4. [Rule 1 - Bug] Fixed broken time boundaries in ChatPane's inline getGreeting**
- **Found during:** Task 2 orientation (pre-existing code review)
- **Issue:** Existing inline `getGreeting()` used `hour < 12` (returns "morning" for midnight/1am/2am/3am/4am) and `hour < 17` (misses 17:xx as afternoon). UI-SPEC requires 05–11 = morning, 12–17 = afternoon, 18–04 = evening.
- **Fix:** Deleted inline implementation; `lib/onboarding.ts` has the correct boundaries.
- **Commit:** `2ccd25c`

### Intentional Scope Exclusions (documented, not bugs)

**checkA11y skipped** — `jest-axe` and `vitest-axe` are not installed in the project. The plan's SuggestionChips test mentioned `checkA11y`. Manual ARIA attribute tests (`role`, `aria-label`, `tabIndex`, `aria-hidden`, `aria-level`, `aria-live`) cover the accessibility contract without the automated axe runner.

## TDD Gate Compliance

- RED gate: commit `59515ff` — `test(onboarding): add failing tests...` (imports failed, genuine RED)
- GREEN gate: commit `2ccd25c` — `feat(onboarding): implement Greeting + SuggestionChips...`
- REFACTOR gate: not needed — implementation was clean on first pass

## Known Stubs

None. All four chips use static developer-defined text (no user-supplied data). The Share button in FirstArtifactToast is intentionally disabled with tooltip "Sharing coming in v1.1" per UI-SPEC — this is documented design, not a stub.

## Threat Flags

None. Changes are confined to client-side UI:
- localStorage key stores a boolean flag ("true"/"false"), no PII
- `getGreeting()` uses client-side `Date()`, no server calls
- Chip texts are static constants, no user-supplied data injection

## Self-Check: PASSED

Files created:
- [x] `studio/src-ui/src/lib/onboarding.ts` — exists
- [x] `studio/src-ui/src/lib/onboarding.test.ts` — exists
- [x] `studio/src-ui/src/components/onboarding/Greeting.tsx` — exists
- [x] `studio/src-ui/src/components/onboarding/Greeting.test.tsx` — exists
- [x] `studio/src-ui/src/components/onboarding/SuggestionChips.tsx` — exists
- [x] `studio/src-ui/src/components/onboarding/SuggestionChips.test.tsx` — exists
- [x] `studio/src-ui/src/components/onboarding/FirstArtifactToast.tsx` — exists
- [x] `studio/src-ui/src/components/onboarding/FirstArtifactToast.test.tsx` — exists
- [x] `studio/src-ui/src/components/onboarding/index.ts` — exists

Commits:
- [x] `59515ff` — RED phase test commit exists
- [x] `2ccd25c` — GREEN phase implementation commit exists

Tests: 34/34 passing (`pnpm exec vitest run` on 4 onboarding test files)
