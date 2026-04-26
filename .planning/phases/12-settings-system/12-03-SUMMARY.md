---
phase: 12-settings-system
plan: "03"
subsystem: studio-ui
tags: [theme, css-tokens, zustand, next-themes, SET-04]
dependency_graph:
  requires: []
  provides:
    - useSettingsStore (settings-store.ts) with Theme type and persist
    - 13 dark-theme CSS tokens (--bg-deep et al.) + 6 light overrides in tokens.css
    - ThemeProvider (App.tsx) + ThemeSynchronizer (Shell.tsx) wiring
  affects:
    - studio/src-ui/src/styles/tokens.css
    - studio/src-ui/src/App.tsx
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/stores/settings-store.ts
    - studio/src-ui/src/hooks/__tests__/use-theme.test.ts
tech_stack:
  added:
    - next-themes ThemeProvider (class-based dark/light switching)
    - Zustand persist middleware for helios-settings localStorage key
  patterns:
    - ThemeSynchronizer bridge component (store → next-themes)
    - TDD red/green for Zustand store behavior
key_files:
  created:
    - studio/src-ui/src/stores/settings-store.ts
    - studio/src-ui/src/hooks/__tests__/use-theme.test.ts
  modified:
    - studio/src-ui/src/styles/tokens.css
    - studio/src-ui/src/App.tsx
    - studio/src-ui/src/components/layout/Shell.tsx
decisions:
  - "Added flat --bg-deep hex tokens alongside existing --color-bg-deep OKLCH tokens to avoid breaking Phase 2-11 code while satisfying SET-04 token contract"
  - "Moved :root.light override outside media query so user-chosen Light applies regardless of OS dark/light setting; system-default uses :root:not(.dark):not(.light) media query"
  - "ThemeSynchronizer renders inside TooltipProvider in Shell (not inside div) for early DOM effect"
metrics:
  duration_seconds: 151
  completed_date: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_modified: 3
  files_created: 2
---

# Phase 12 Plan 03: Theme System (CSS Tokens + Settings Store) Summary

**One-liner:** Dark/light theme system using next-themes class-based switching with 13 OKLCH-preserved dark tokens + 6 hex light overrides, Zustand persist store, and ThemeSynchronizer bridge.

---

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | CSS token definitions + settings-store + tests | 2b8ae96 | tokens.css, settings-store.ts, use-theme.test.ts |
| 2 | Wire ThemeProvider in App.tsx + ThemeSynchronizer | 27bec89 | App.tsx, Shell.tsx |

---

## Verification Results

- **4 vitest tests pass** (`src/hooks/__tests__/use-theme.test.ts`): default theme 'dark', setTheme('light'), setTheme('system'), Theme type constraint
- **TypeScript compiles clean** — 0 errors before and after changes (`npx tsc --noEmit`)
- **tokens.css** defines all 13 dark tokens (`--bg-deep: #0F0E0D` confirmed) + 6 light overrides + transition rules + reduced-motion guard
- **useSettingsStore** exports `Theme` type and `SettingsStore`, persists via `helios-settings` localStorage key
- **ThemeProvider** wraps `Shell` in App.tsx with `attribute="class"`, `defaultTheme="dark"`, `enableSystem`
- **ThemeSynchronizer** inside Shell.tsx bridges Zustand store → next-themes on mount and theme change

---

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Fixed light-mode override scoping**
- **Found during:** Task 1
- **Issue:** Existing `tokens.css` scoped `:root.light` inside `@media (prefers-color-scheme: light)`, meaning an explicit user selection of Light theme would not apply when OS is set to Dark
- **Fix:** Moved `:root.light` overrides for both flat and legacy `--color-*` tokens outside the media query; media query now only targets `:root:not(.dark):not(.light)` for system-default behavior
- **Files modified:** `studio/src-ui/src/styles/tokens.css`
- **Commit:** 2b8ae96

**2. [Rule 3 - Blocking] Added flat --bg-deep tokens alongside existing --color-bg-deep OKLCH tokens**
- **Found during:** Task 1
- **Issue:** Plan requires `--bg-deep: #0F0E0D` (flat hex names) but Phase 02 convention uses `--color-bg-deep: oklch(...)`. Replacing the Phase 02 tokens would break Shell.tsx line 155 (`bg-[var(--color-bg-deep)]`) and all Phase 2–11 components.
- **Fix:** Added new `:root` block with the 13 flat `--bg-*` hex tokens alongside the existing `@theme` OKLCH block. Both coexist. Phase 12 components use flat names; Phase 2–11 code uses `--color-*` names unchanged.
- **Files modified:** `studio/src-ui/src/styles/tokens.css`
- **Commit:** 2b8ae96

---

## Known Stubs

None — theme switching is fully wired. `useSettingsStore` defaults to `'dark'`, ThemeSynchronizer applies it on mount.

---

## Threat Flags

No new security-relevant surface introduced. Theme state flows: localStorage (cosmetic, no privilege boundary) → Zustand store → next-themes class on `<html>`. Per plan threat model T-12-07 and T-12-08: both accepted as cosmetic/non-sensitive.

---

## Self-Check: PASSED

- `studio/src-ui/src/stores/settings-store.ts` — FOUND
- `studio/src-ui/src/hooks/__tests__/use-theme.test.ts` — FOUND
- `studio/src-ui/src/styles/tokens.css` (modified) — FOUND
- `studio/src-ui/src/App.tsx` (modified) — FOUND
- `studio/src-ui/src/components/layout/Shell.tsx` (modified) — FOUND
- Commit 2b8ae96 — FOUND
- Commit 27bec89 — FOUND
