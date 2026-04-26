---
phase: 12-settings-system
plan: "05"
subsystem: studio-ui
tags: [settings, ui, tdd, keyboard-shortcuts, theme]
dependency_graph:
  requires: ["12-03"]
  provides: [settings-panel-shell, appearance-section, cmd-comma-shortcut]
  affects: [studio/src-ui/src/components/layout/Shell.tsx]
tech_stack:
  added: ["@testing-library/react", "@testing-library/jest-dom", "@testing-library/user-event"]
  patterns: [left-nav-modal, radix-dialog, zustand-store, tdd-red-green]
key_files:
  created:
    - studio/src-ui/src/components/settings/SettingsPanel.tsx
    - studio/src-ui/src/components/settings/SettingsSidebar.tsx
    - studio/src-ui/src/components/settings/AppearanceSection.tsx
    - studio/src-ui/src/hooks/__tests__/settings-panel.test.tsx
    - studio/src-ui/src/test-setup.ts
  modified:
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/components/settings/index.ts
    - studio/src-ui/src/hooks/use-keyboard-shortcuts.ts
    - studio/src-ui/vite.config.ts
decisions:
  - "GlobalMemorySection wrapper added to satisfy GlobalMemoryToggle required props (enabled/onToggle) without modifying the Phase 9 component"
  - "satisfies (not as const satisfies) used for NAV_CONFIG to avoid over-narrowing that broke flatMap().find() return type"
  - "Test file uses .tsx extension (plan said .ts) because JSX rendering requires .tsx"
  - "DefaultModel and Profile placeholder nav items added (missing from plan NAV_CONFIG but required by must_haves.truths section listing)"
metrics:
  duration_minutes: 65
  completed: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_created: 5
  files_modified: 4
---

# Phase 12 Plan 05: Settings Panel Shell Summary

Left-nav settings modal (Linear pattern) replacing the Phase 5 tabbed SettingsOverlay with a proper 900px modal featuring a 200px sidebar, full-text search, 6 nav sections, and live theme switching via AppearanceSection.

## What Was Built

### SettingsPanel.tsx
Radix Dialog modal (900px max-width, 560px min-height). Internal `activeSection` state (default `"appearance"`). Renders `SettingsSidebar` left + scrollable content area right. Section switching uses `key={activeSection}` with 200ms easeOutQuint CSS `@keyframes settingsSectionSlideIn` (translate 8px→0 + opacity, collapses to opacity-only under `prefers-reduced-motion`).

NAV_CONFIG covers all 6 sections: General (Appearance, Keyboard Shortcuts), Models (API Keys, Default Model, Spend Cap), Memory (Project Memory, Global Memory), Projects (Manage Projects), MCP (MCP Servers — disabled), Account (Profile, Export Data). Placeholder components used for items filled by Plans 07/08/future.

Threat T-12-13 mitigated: MCP nav item has `disabled: true` → `pointer-events: none`, `aria-disabled="true"`, button `disabled` attribute.

### SettingsSidebar.tsx
200px left panel with Lucide Search icon input. Filters `navConfig` by `searchQuery`: items matched by label OR section name; sections with 0 visible items are hidden entirely. Active item: `border-l-2` accent color + `font-weight: 500` + `aria-current="page"`. ARIA: `role="navigation" aria-label="Settings sections"`, items `role="menuitem"`.

### AppearanceSection.tsx
Three-option segmented control (Dark/Light/System) with `role="radiogroup" aria-label="Color theme"`. Active option gets `--accent` border + `--fg-primary` text. Clicking calls `useSettingsStore().setTheme(value)` — live preview via ThemeSynchronizer in Shell.

### Keyboard Shortcut (use-keyboard-shortcuts.ts)
Added `onOpenSettings?: () => void` to `ShortcutHandlers`. Handler: `Cmd+,` → `e.preventDefault(); onOpenSettings?.()`. Added to `useEffect` dependency array.

### Shell.tsx
Wired `onOpenSettings: useCallback(() => setSettingsOpen(true), [])` into `useKeyboardShortcuts`. Replaced `<SettingsOverlay>` with `<SettingsPanel>`. Removed unused `SettingsOverlay` import.

### Test Infrastructure (Rule 3)
- Installed `@testing-library/react`, `@testing-library/jest-dom`, `@testing-library/user-event`
- Added `test` block to `vite.config.ts` with `environment: "jsdom"`, `environmentOptions.jsdom.url: "http://localhost/"`, `setupFiles: ["./src/test-setup.ts"]`
- `test-setup.ts` imports `@testing-library/jest-dom` (extends vitest `expect`) and patches `window.localStorage` with real jsdom Storage (vitest's `populateGlobal` loses Storage prototype methods)

## TDD Gate Compliance

| Gate | Commit | Status |
|------|--------|--------|
| RED | `f577299` `test(12-05): add failing tests for settings panel shell` | PASS — import failed (SettingsPanel didn't exist) |
| GREEN | `4d99454` `feat(12-05): implement SettingsPanel, SettingsSidebar, AppearanceSection` | PASS — 4/4 tests |
| Task 2 | `84472da` `feat(12-05): wire cmd+comma shortcut and swap SettingsOverlay → SettingsPanel` | PASS — tsc clean |

## Verification Results

```
npx vitest run src/hooks/__tests__/settings-panel.test.tsx
PASS (4) FAIL (0)

npx tsc --noEmit  (plan-relevant files)
→ 0 errors
```

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Missing @testing-library/react**
- **Found during:** Task 1 RED gate setup
- **Issue:** `@testing-library/react` absent from devDependencies; required for DOM rendering tests
- **Fix:** `npm install --save-dev @testing-library/react @testing-library/jest-dom @testing-library/user-event`
- **Files modified:** `package.json`, `package-lock.json`
- **Commit:** `f577299`

**2. [Rule 3 - Blocking] jsdom localStorage not functional in vitest worker**
- **Found during:** Task 1 GREEN gate (all 4 tests failed with `storage.setItem is not a function`)
- **Issue:** vitest's `populateGlobal` copies window properties but the Storage proxy object loses its prototype methods. `window.localStorage.setItem` is `undefined` in the test worker.
- **Fix:** Added `test-setup.ts` that re-assigns `window.localStorage` from `window.jsdom.window.localStorage` (the real Storage instance). Added `setupFiles` to `vite.config.ts`.
- **Files modified:** `src/test-setup.ts`, `studio/src-ui/vite.config.ts`
- **Commit:** `4d99454`

**3. [Rule 1 - Bug] Test file extension .ts → .tsx**
- **Found during:** Task 1 setup
- **Issue:** Plan specified `settings-panel.test.ts` but JSX rendering requires `.tsx`
- **Fix:** Created as `settings-panel.test.tsx`
- **Commit:** `f577299`

**4. [Rule 2 - Missing] DefaultModel + Profile nav items absent from plan NAV_CONFIG**
- **Found during:** Task 1 implementation
- **Issue:** Plan's `must_haves.truths` specifies "Models: API Keys, Default Model, Spend Cap" and "Account: Profile, Export Data" but plan's `NAV_CONFIG` code snippet omits DefaultModel and Profile
- **Fix:** Added `DefaultModelPlaceholder` and `ProfilePlaceholder` components; added to NAV_CONFIG under Models and Account sections
- **Files modified:** `SettingsPanel.tsx`
- **Commit:** `4d99454`

**5. [Rule 1 - Bug] GlobalMemoryToggle required props**
- **Found during:** Task 2 TypeScript compile check
- **Issue:** `GlobalMemoryToggle` requires `enabled: boolean` and `onToggle: (enabled: boolean) => void` props (Phase 9 component); bare `<GlobalMemoryToggle />` fails type-check
- **Fix:** Added `GlobalMemorySection` wrapper component that manages local state and passes required props; no modification to Phase 9 component
- **Files modified:** `SettingsPanel.tsx`
- **Commit:** `84472da`

**6. [Rule 1 - Bug] `as const satisfies` caused flatMap().find() to return `unknown`**
- **Found during:** Task 2 TypeScript compile check
- **Issue:** `as const` made NAV_CONFIG items too narrowly typed; `flatMap().find()` on the result typed `item` as `unknown`
- **Fix:** Changed `as const satisfies` → `satisfies` only; TypeScript infers mutable array type while still validating shape
- **Files modified:** `SettingsPanel.tsx`
- **Commit:** `84472da`

### Deferred Items

Pre-existing TS6133 errors in `HistoryStrip.tsx` (unused `KeyboardEvent`) and `src/hooks/__tests__/use-version-history.test.ts` (unused `beforeEach`) are out-of-scope — in files not modified by this plan.

### Out of Scope (Not Implemented)

- **Reduced-motion toggle** in AppearanceSection: `must_haves.artifacts` mentioned "reduced-motion toggle" but `files_modified` does not include `settings-store.ts` and no `reducedMotion` field exists. CSS `prefers-reduced-motion` media query IS applied to the animation, but there is no explicit toggle UI. This is consistent with `settings-store.ts` scope boundary.

## Known Stubs

| Stub | File | Reason |
|------|------|--------|
| `ShortcutsPlaceholder` | `SettingsPanel.tsx` | Keyboard shortcut config UI deferred to future update |
| `DefaultModelPlaceholder` | `SettingsPanel.tsx` | Default model config deferred to future plan |
| `ProjectsPlaceholder` | `SettingsPanel.tsx` | Filled by Plan 07 |
| `McpPlaceholder` | `SettingsPanel.tsx` | Filled by Phase 11 (already implemented in McpSettingsPanel, will be wired in a future plan) |
| `ProfilePlaceholder` | `SettingsPanel.tsx` | Filled by Plan 08 |
| `ExportPlaceholder` | `SettingsPanel.tsx` | Filled by Plan 08 |

These stubs do NOT prevent the plan goal (SET-03 unified searchable settings surface + SET-04 theme toggle) from being achieved. The core navigation shell, search, and Appearance section all function.

## Self-Check: PASSED

All created files verified present on disk. All task commits verified in git log.

| Check | Result |
|-------|--------|
| SettingsPanel.tsx | FOUND |
| SettingsSidebar.tsx | FOUND |
| AppearanceSection.tsx | FOUND |
| settings-panel.test.tsx | FOUND |
| test-setup.ts | FOUND |
| 12-05-SUMMARY.md | FOUND |
| commit f577299 (RED) | FOUND |
| commit 4d99454 (GREEN) | FOUND |
| commit 84472da (Task 2) | FOUND |
