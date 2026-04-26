---
phase: 13-accessibility-onboarding
plan: "05"
subsystem: studio-ui-onboarding
tags: [onboarding, contextual-tips, first-launch, settings, tdd, accessibility]
dependency_graph:
  requires: [13-01-PLAN, 13-02-PLAN, 13-03-PLAN, 13-04-PLAN]
  provides: [contextual-tip-state-machine, first-launch-screen, settings-reset-tips]
  affects: [Composer, CitationChip, ArtifactPane, SettingsPanel, Shell, AboutSection]
tech_stack:
  added: []
  patterns:
    - useContextualTip hook: throttle + concurrent cap + localStorage dismiss state machine
    - ContextualTip: role=tooltip popover with Escape dismiss and CSS fade animation
    - FirstLaunchScreen: full-screen BYOK entry with markFirstLaunchDismissed gate
    - localStorage error-safety: all reads/writes wrapped in try/catch (Safari private mode)
key_files:
  created:
    - studio/src-ui/src/hooks/use-contextual-tip.ts
    - studio/src-ui/src/hooks/use-contextual-tip.test.ts
    - studio/src-ui/src/components/onboarding/ContextualTip.tsx
    - studio/src-ui/src/components/onboarding/ContextualTip.test.tsx
    - studio/src-ui/src/components/onboarding/FirstLaunchScreen.tsx
    - studio/src-ui/src/components/onboarding/FirstLaunchScreen.test.tsx
  modified:
    - studio/src-ui/src/lib/onboarding.ts
    - studio/src-ui/src/components/onboarding/index.ts
    - studio/src-ui/src/components/chat/Composer.tsx
    - studio/src-ui/src/components/chat/CitationChip.tsx
    - studio/src-ui/src/components/artifact/ArtifactPane.tsx
    - studio/src-ui/src/components/settings/SettingsPanel.tsx
    - studio/src-ui/src/components/settings/AboutSection.tsx
    - studio/src-ui/src/components/layout/Shell.tsx
decisions:
  - "General tab is in SettingsPanel.tsx (not SettingsOverlay.tsx) — Reset button wired via AboutSection.tsx which already had a placeholder implementation"
  - "useReducedMotion hook not available (Plan 01 did not create one) — used CSS @media prefers-reduced-motion directly, consistent with all other components in codebase"
  - "checkA11y not installed — manual ARIA assertions used in tests, consistent with existing test pattern in SuggestionChips.test.tsx"
  - "tip-byok-settings wired in SettingsPanel.tsx content area (api-keys section) rather than SettingsOverlay.tsx — SettingsPanel replaced SettingsOverlay in Phase 12"
metrics:
  duration: "~35 minutes"
  completed: "2026-04-26T10:25:13Z"
  tasks_completed: 2
  files_changed: 14
---

# Phase 13 Plan 05: Contextual Tips + First-Launch Screen Summary

Delivered the second half of SESS-05: contextual tooltip state machine with 5 tip locations (throttle 30s, concurrent cap 2, localStorage dismiss-forever), FirstLaunchScreen for BYOK entry, and Settings "Reset onboarding tips" wired to `resetAllTips()`.

## Tasks Completed

| Task | Type | Description | Commit |
|------|------|-------------|--------|
| 1 | RED | Failing tests for useContextualTip, ContextualTip, FirstLaunchScreen | c4a3e59 |
| 2 | GREEN | Full implementation: hook, components, 5 tip locations, Settings wire | aa90d85 |

## What Was Built

### `lib/onboarding.ts` extensions
- `TIP_IDS` const array + `TipId` type (5 IDs)
- `isTipDismissed()`, `dismissTip()`, `resetAllTips()` — localStorage with try/catch safety
- `isFirstLaunchDismissed()`, `markFirstLaunchDismissed()` — first-launch gate

### `hooks/use-contextual-tip.ts`
State machine hook: 30-second throttle between new tips, max 2 concurrent tips visible, localStorage-backed dismiss-forever. Returns `canShowTip`, `showTip`, `hideTip`, `onDismiss`, `activeTips`, `isTipDismissed`.

### `components/onboarding/ContextualTip.tsx`
Tooltip popover: `role="tooltip"`, `id="tooltip-{id}"`, 240px max-width, `--bg-raised` background, "Got it" dismiss button (`aria-label="Dismiss this tip forever"`), Escape key dismiss, 150ms CSS fade-in (reduced motion: instant).

### `components/onboarding/FirstLaunchScreen.tsx`
Full-screen BYOK entry: "Welcome to Helios" heading, "Add your own API keys" primary CTA, "Start Pro trial — 7 days free" disabled button, "Skip for now, I'll add keys later" skip button. BYOK reachable in ≤ 3 Tab presses.

### 5 Tip Locations Wired

| Tip ID | Location | Trigger |
|--------|----------|---------|
| `tip-slash-menu` | Composer.tsx | First "/" typed in onChange handler |
| `tip-at-mention` | Composer.tsx | First "@" typed in onChange handler |
| `tip-memory-chip` | CitationChip.tsx | First render with citations via useEffect |
| `tip-artifact-pane` | ArtifactPane.tsx | First artifact created (tabs: 0→1) |
| `tip-byok-settings` | SettingsPanel.tsx | First visit to api-keys section via useEffect |

### Settings Reset + FirstLaunchScreen
- `AboutSection.tsx`: replaced inline placeholder with `resetAllTips()` import
- `Shell.tsx`: mounts `FirstLaunchScreen` when `providers.length === 0 && !firstLaunchDismissed`; `onAddKeys` opens `SettingsPanel`; `onSkip` calls `markFirstLaunchDismissed()`

## Test Results

All 30 tests in the 3 new test files pass (GREEN confirmed):
- `use-contextual-tip.test.ts`: 14 tests — throttle, concurrent cap, localStorage dismiss, canShowTip/showTip/hideTip/onDismiss, TipId type coverage, resetAllTips
- `ContextualTip.test.tsx`: 9 tests — role=tooltip, id pattern, Got it button, Escape dismiss, aria-label, optional title
- `FirstLaunchScreen.test.tsx`: 7 tests — Welcome heading, primary CTA, skip link, Pro trial disabled, click callbacks

Pre-existing failing test `session-store.test.ts > getGroupedSessions` is unrelated to this plan (date-based grouping, was failing before this plan).

TypeScript: 0 new errors. 6 pre-existing errors in unrelated files (CodeSelectionContextMenu, HistoryStrip, MarkdownRenderer, CommandPalette, use-version-history.test) — all were present before this plan.

## Deviations from Plan

### Auto-adjusted Issues

**1. [Rule 3 - Blocker] General tab lives in SettingsPanel.tsx, not SettingsOverlay.tsx**
- Found during: Task 2 orientation
- Issue: Plan said "SettingsOverlay.tsx General tab", but Phase 12 replaced SettingsOverlay with SettingsPanel. AboutSection.tsx already had a placeholder `handleResetOnboardingTips()` inline implementation.
- Fix: Wired `resetAllTips()` import in `AboutSection.tsx`, replacing the placeholder. Added `tip-byok-settings` to `SettingsPanel.tsx` (not SettingsOverlay).
- Files modified: `AboutSection.tsx`, `SettingsPanel.tsx`
- Commits: aa90d85

**2. [Rule 2 - Missing] localStorage error safety**
- Found during: Task 2 implementation
- Issue: CLAUDE.md "design for failure" requires IO path resilience. localStorage throws in Safari private mode / quota exceeded.
- Fix: All 6 localStorage functions in `lib/onboarding.ts` wrapped in try/catch with safe fallback returns.
- Files modified: `studio/src-ui/src/lib/onboarding.ts`
- Commits: aa90d85

**3. [Rule 1 - Pattern] useReducedMotion hook not available**
- Found during: Task 2 — Plan referenced `useReducedMotion()` from Plan 01, but no such hook exists in the codebase.
- Fix: Used CSS `@media (prefers-reduced-motion: reduce)` directly in ContextualTip's `<style>` block — consistent with AboutSection.tsx, McpSettingsPanel.tsx, SettingsPanel.tsx, and StreamingCaret.tsx patterns.
- Files modified: `ContextualTip.tsx`
- Commits: aa90d85

**4. [Rule 1 - Pattern] checkA11y not installed**
- Found during: Task 1 — `SuggestionChips.test.tsx` explicitly comments "checkA11y (jest-axe/vitest-axe) is skipped — not installed".
- Fix: Replaced `checkA11y` test cases with manual ARIA assertions (role, id, aria-label attributes) following the established pattern.
- Files modified: all 3 test files
- Commits: c4a3e59

## Known Stubs

None — all tip placements are fully wired with real trigger conditions and real copy text.

## Threat Flags

No new threat surface beyond what was declared in the plan's threat model (T-13-12, T-13-13, T-13-14).

## Self-Check: PASSED

| Check | Result |
|-------|--------|
| `use-contextual-tip.ts` exists | FOUND |
| `use-contextual-tip.test.ts` exists | FOUND |
| `ContextualTip.tsx` exists | FOUND |
| `ContextualTip.test.tsx` exists | FOUND |
| `FirstLaunchScreen.tsx` exists | FOUND |
| `FirstLaunchScreen.test.tsx` exists | FOUND |
| `lib/onboarding.ts` modified | FOUND |
| `13-05-SUMMARY.md` created | FOUND |
| RED commit `c4a3e59` | FOUND |
| GREEN commit `aa90d85` | FOUND |
| 30 new tests pass | PASS |
| 0 new TypeScript errors | PASS |
