---
phase: 13-accessibility-onboarding
plan: "04"
subsystem: studio-ui
tags: [a11y, aria, landmarks, keyboard-nav, tdd, set-08, set-09]
dependency_graph:
  requires: [13-01-PLAN, 13-02-PLAN]
  provides: [shell-landmarks, skip-to-content, tabstrip-aria, sessionlist-aria]
  affects: [Shell.tsx, TabStrip.tsx, SessionList.tsx, ArtifactPane.tsx, Sidebar.tsx]
tech_stack:
  added: []
  patterns:
    - ARIA landmark regions (nav/main/region) in Shell layout
    - Skip-to-content hidden link pattern via .skip-to-content CSS class
    - ARIA tablist/tab/tabpanel pattern on artifact TabStrip
    - role=listitem + aria-label on virtualised SessionList rows
    - Global :focus-visible accent ring (2px solid #E8833A)
key_files:
  created:
    - studio/src-ui/src/components/layout/SkipToContent.tsx
    - studio/src-ui/src/components/layout/Shell.test.tsx
    - studio/src-ui/src/lib/a11y/axe.ts
  modified:
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/components/layout/Sidebar.tsx
    - studio/src-ui/src/components/artifact/TabStrip.tsx
    - studio/src-ui/src/components/artifact/ArtifactPane.tsx
    - studio/src-ui/src/components/sidebar/SessionList.tsx
    - studio/src-ui/src/styles/globals.css
decisions:
  - "Wrap Sidebar with <nav> in Shell rather than adding role to Sidebar root — keeps landmark in Shell where layout is owned"
  - "Close button on Tab converted from <span role='button'> to real <button> sibling to fix axe interactive-inside-interactive violation"
  - "ArtifactPane tabpanel id renamed from artifact-content-{id} to artifact-panel-{id} to match TabStrip aria-controls"
  - "SettingsOverlay uses shadcn Tabs (Radix) which auto-provides tablist/tab ARIA — no changes needed"
metrics:
  duration: ~25 minutes
  completed: "2026-04-26"
  tasks_completed: 2
  files_changed: 9
---

# Phase 13 Plan 04: ARIA Hardening — Shell Landmarks, Skip Link, TabStrip, SessionList Summary

One-liner: Shell landmark regions (nav/main/region) + skip-to-content link + ARIA tablist/tab pattern on artifact TabStrip + role=listitem on SessionList rows, all verified by 7 passing axe regression tests.

## What Was Built

### Task 1 (RED) — `test(a11y): add failing axe regression tests for Shell landmarks and TabStrip ARIA`
Commit: `ffbe056`

Written `Shell.test.tsx` with 7 test assertions that fail against the pre-change Shell:
1. `<nav aria-label="Conversation history">` exists
2. `role="main"` element exists
3. `role="region" aria-label="Artifact viewer"` exists
4. Skip link `href="#main-content"` exists as first focusable element
5. Skip link is first in tab order
6. `checkA11y` passes on rendered Shell fragment
7. TabStrip static render verifies tablist/tab/aria-selected pattern

Mock strategy: all Zustand stores, Tauri IPC, next-themes, sonner, and all child components mocked for landmark isolation.

### Task 1.5 (Rule 3 Deviation) — `chore(a11y): port axe.ts from Plan 13-01`
Commit: `19d018c`

Ported `axe.ts` from Plan 13-01's GREEN commit (`ceb1c8c`) which was not merged into this worktree's base. Minimal dependency fix — only `axe.ts` ported, not `state-indicator.tsx` or `use-reduced-motion.ts` (out of scope per SCOPE BOUNDARY rule).

### Task 2 (GREEN) — `feat(a11y): add Shell landmarks + skip link + TabStrip/SessionList ARIA roles`
Commit: `70d7188`

**SkipToContent.tsx** (new):
- First focusable element in DOM, `href="#main-content"`
- Visually hidden by default (`left: -9999px`), visible on `:focus-visible`

**Shell.tsx**:
- `<SkipToContent />` rendered before `TitleBar` as first child of `TooltipProvider`
- Sidebar wrapped in `<nav aria-label="Conversation history">` landmark
- `<div id="main-content" role="main">` wraps ChatPane + TodoPanel
- `<div role="region" aria-label="Artifact viewer">` wraps ArtifactPane area

**Sidebar.tsx**:
- Added `aria-label="Conversation history"` to `<aside>` element

**TabStrip.tsx**:
- Container: `role="tablist" aria-label="Artifact tabs"`
- Each Tab: `role="tab" aria-selected={isActive} aria-controls="artifact-panel-{id}" aria-label="{title}, {kind}"`
- Close button converted from `<span role="button">` to real `<button>` sibling (fixes axe violation)
- ArrowLeft/ArrowRight/Home/End keyboard navigation on tablist

**ArtifactPane.tsx**:
- Tabpanel id renamed from `artifact-content-{id}` to `artifact-panel-{id}`
- Added `aria-labelledby="artifact-tab-{id}"` to tabpanel div

**SessionList.tsx**:
- Added `formatRelativeDate()` helper
- Scroll container: `role="list" aria-label="Conversations"`
- Session row wrappers: `role="listitem" aria-label="{title}, {relative date}"`

**globals.css**:
- Global `:focus-visible { outline: 2px solid var(--color-accent, #E8833A); outline-offset: 2px; }`
- `:focus:not(:focus-visible) { outline: none; }` for mouse users
- `.skip-to-content` and `.skip-to-content:focus-visible` rules

## Test Results

```
Shell.test.tsx — 7 tests — PASS (0 failures)
  ✓ renders nav with aria-label="Conversation history"
  ✓ renders role="main" element
  ✓ renders role="region" aria-label="Artifact viewer"
  ✓ renders skip link href="#main-content"
  ✓ skip link is first focusable element in tab order
  ✓ checkA11y passes on Shell fragment (0 axe violations)
  ✓ TabStrip static render: tablist/tab/aria-selected pattern
```

Pre-existing failures (out of scope — Plan 13-01 GREEN not merged into base):
- `use-reduced-motion.test.ts` — missing `use-reduced-motion.ts` implementation
- `state-indicator.test.tsx` — missing `state-indicator.tsx` implementation
- `session-store.test.ts` (1 test) — pre-existing store test failure

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Ported axe.ts from Plan 13-01 GREEN**
- **Found during:** Task 1 setup
- **Issue:** `axe.ts` was missing from this worktree's base (`84379e0`). Plan 13-01's GREEN commit (`ceb1c8c`) was not merged. `Shell.test.tsx` imports `checkA11y from "@/lib/a11y/axe"`.
- **Fix:** Ported only `axe.ts` content from `ceb1c8c`. Left `state-indicator.tsx` and `use-reduced-motion.ts` out of scope (their tests pre-exist in base as RED; porting would risk merge conflicts when 13-01 branch is integrated).
- **Files modified:** `studio/src-ui/src/lib/a11y/axe.ts` (new)
- **Commit:** `19d018c`

**2. [Rule 1 - Bug] Fixed axe interactive-element-inside-interactive on Tab close button**
- **Found during:** Task 2 implementation
- **Issue:** TabStrip `Tab` component had `<span role="button" tabIndex={-1}>` nested inside `<button>` — axe reports `interactive-element-inside-interactive` violation.
- **Fix:** Converted close icon from `<span role="button">` to real `<button>` sibling (still inside the outer button's flex layout, `tabIndex={-1}` kept so it doesn't break tab flow).
- **Files modified:** `studio/src-ui/src/components/artifact/TabStrip.tsx`
- **Commit:** `70d7188`

**3. [Plan scope gap] StateIndicator wiring not implemented**
- **Noted in plan's must_haves:** "StateIndicator is used for MCP connection states, agent phases, and validation results"
- **Status:** This truth was not covered by either Task 1 or Task 2 actions. StateIndicator is missing from this worktree entirely (Plan 13-01 GREEN not merged). Wiring StateIndicator into MCP/agent/validation surfaces is a follow-up task for after Plan 13-01's implementations are integrated.
- **Impact:** None on this plan's success criteria (all 6 criteria pass).

**4. [Design decision] SettingsOverlay — no changes needed**
- **Planned:** Add `role="menuitem"` `aria-current` to settings nav items.
- **Finding:** SettingsOverlay uses shadcn `Tabs` (Radix UI) which auto-provides `role="tablist"`, `role="tab"`, `aria-selected` semantics. No custom nav needing `role="menuitem"`. Dialog has `role="dialog"` from shadcn. ARIA coverage complete without modification.
- **Impact:** Plan's done criteria still met; SettingsOverlay ARIA is Radix-managed.

## Known Stubs

None. All implemented functionality is wired to real component state.

## Threat Flags

None. Changes are DOM attribute additions (ARIA roles/labels, CSS). No new network endpoints, auth paths, file access patterns, or schema changes. The skip-to-content `href="#main-content"` is a same-page fragment — no cross-origin risk (T-13-10 in plan threat register: accepted).

## Self-Check

**Created files exist:**
- `studio/src-ui/src/components/layout/SkipToContent.tsx` — FOUND
- `studio/src-ui/src/components/layout/Shell.test.tsx` — FOUND
- `studio/src-ui/src/lib/a11y/axe.ts` — FOUND

**Commits exist:**
- `19d018c` — FOUND (chore: axe.ts port)
- `ffbe056` — FOUND (test: RED Shell tests)
- `70d7188` — FOUND (feat: GREEN ARIA implementation)

**Verification criteria:**
- `grep "role=" TabStrip.tsx | grep tablist` — returns result (lines 201, 212)
- `grep "role=" SessionList.tsx | grep listitem` — returns result (line 287)
- `grep "SkipToContent" Shell.tsx` — returns result (lines 5, 232, 236, 265)
- No TypeScript errors in modified files (pre-existing errors in unrelated files)

## Self-Check: PASSED
