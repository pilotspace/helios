---
phase: 08-artifact-editing-diff
plan: 06
subsystem: studio-ui
tags: [element-picker, surgical-regen, postmessage, context-menu, tdd]
dependency_graph:
  requires: [08-03]
  provides: [element-picker-overlay, code-selection-context-menu, use-element-picker, use-surgical-regen]
  affects: [HtmlRenderer, ReactRenderer, CodeRenderer, TopChrome, MentionChipDisplay, composer-store]
tech_stack:
  added: [jsdom (dev)]
  patterns: [postMessage protocol, state machine, radix context menu, iframe script injection]
key_files:
  created:
    - studio/src-ui/src/hooks/use-element-picker.ts
    - studio/src-ui/src/hooks/use-surgical-regen.ts
    - studio/src-ui/src/hooks/__tests__/use-element-picker.test.ts
    - studio/src-ui/src/hooks/__tests__/use-surgical-regen.test.ts
    - studio/src-ui/src/components/artifact/ElementPickerOverlay.tsx
    - studio/src-ui/src/components/artifact/CodeSelectionContextMenu.tsx
    - studio/src-ui/src/lib/picker-script.ts
  modified:
    - studio/src-ui/src/components/artifact/renderers/HtmlRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/ReactRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/CodeRenderer.tsx
    - studio/src-ui/src/components/artifact/TopChrome.tsx
    - studio/src-ui/src/components/chat/MentionChipDisplay.tsx
    - studio/src-ui/src/types/chat.ts
    - studio/src-ui/package.json
    - pnpm-lock.yaml
decisions:
  - "Added 'element' to MentionChip category union (new discriminant) with Crosshair icon"
  - "Extracted createPickerController/createSurgicalRegenController for React-free testability"
  - "Disabled Monaco's built-in context menu in favor of Radix ContextMenu wrapper"
  - "jsdom added as dev dependency for DOM-dependent hook tests"
  - "Picker script appended to srcdoc (not injected via postMessage) for simplicity"
metrics:
  duration: 15m
  completed: 2026-04-25T23:56:18Z
  tasks_completed: 2
  tasks_total: 2
  tests_passing: 15
  files_created: 7
  files_modified: 8
---

# Phase 08 Plan 06: Element Picker and Surgical Regeneration Summary

Element picker for HTML/React previews with postMessage protocol and surgical code regeneration via Monaco selection context menu -- both features enabling targeted AI interaction with specific elements and code regions.

## Task Execution

### Task 1: Element picker -- postMessage protocol + overlay + TopChrome toggle

| Aspect | Detail |
|--------|--------|
| Commit (RED) | `07c0748` test(08-06): add failing tests for element picker hook |
| Commit (GREEN) | `83a540e` feat(08-06): element picker with postMessage protocol and TopChrome toggle |
| Tests | 8 passing |
| Files created | use-element-picker.ts, ElementPickerOverlay.tsx, picker-script.ts |
| Files modified | HtmlRenderer.tsx, ReactRenderer.tsx, TopChrome.tsx, MentionChipDisplay.tsx, chat.ts |

**Implementation details:**

- **State machine**: OFF -> ACTIVE -> HIGHLIGHT, with CHIP_INSERTED (auto-transition to OFF after selection)
- **postMessage protocol**: Parent sends `helios:picker-enable`/`helios:picker-disable` to iframe. Iframe reports `helios:element-hover` (with boundingRect) and `helios:element-selected` (with elementId).
- **Security (T-08-15, T-08-18)**: Validates `event.source === iframeRef.contentWindow` and `event.data.type` starts with `helios:` prefix. Rejects unknown message types and non-iframe sources.
- **ElementPickerOverlay**: Positioned absolutely over iframe using reported boundingRect. 2px accent ring + 20% alpha fill with 80ms easeOutQuint transition. pointer-events: none for click passthrough.
- **HELIOS_PICKER_SCRIPT**: Self-contained script injected at end of iframe srcdoc. Handles mousemove highlight and click selection inside the sandbox.
- **TopChrome toggle**: Crosshair icon button after AutosaveIndicator. Visible only for HTML/React/JSX kinds in preview mode. aria-pressed toggling with picker state.
- **MentionChip**: Added `"element"` to category union type. MentionChipDisplay maps it to Crosshair icon.
- **Escape key**: Deactivates picker from any active state.

### Task 2: Surgical regeneration -- code selection context menu + composer prefill

| Aspect | Detail |
|--------|--------|
| Commit (RED) | `dc91123` test(08-06): add failing tests for surgical regeneration hook |
| Commit (GREEN) | `4e9151b` feat(08-06): surgical regeneration with context menu and composer prefill |
| Tests | 7 passing |
| Files created | use-surgical-regen.ts, CodeSelectionContextMenu.tsx |
| Files modified | CodeRenderer.tsx |

**Implementation details:**

- **useSurgicalRegen**: Reads Monaco editor selection range (1-indexed line numbers). `handleRewrite()` prefills composer with `Rewrite lines X-Y of {title}: \n\n\`\`\`\n{selectedText}\n\`\`\``. `handleExplain()` uses "Explain this code" prefix. Both no-op when no selection or null editor.
- **CodeSelectionContextMenu**: Radix ContextMenu wrapping Monaco editor container. Shows "Ask Helios to rewrite this selection" and "Explain this code" when text is selected, plus standard Cut/Copy/Paste items always visible.
- **CodeRenderer integration**: Monaco's built-in `contextmenu` disabled (set to `false`). Radix ContextMenu wraps editor only in edit mode. Selection tracking via `onDidChangeCursorSelection` for menu item visibility.
- **Testability**: Extracted `createSurgicalRegenController` factory for testing without React rendering (same pattern as element picker).

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] jsdom dev dependency**
- **Found during:** Task 1 GREEN phase
- **Issue:** Tests needed DOM APIs (document.createElement, window.addEventListener, MessageEvent) but no jsdom was installed and no vitest environment configured
- **Fix:** Added jsdom@29.0.2 as dev dependency; added `@vitest-environment jsdom` directive to test files
- **Files modified:** studio/src-ui/package.json, pnpm-lock.yaml

**2. [Rule 3 - Blocking] Worktree file path resolution**
- **Found during:** Task 1 GREEN phase
- **Issue:** Initial edits targeted main repo paths instead of worktree copies
- **Fix:** Switched all Read/Edit operations to use worktree-absolute paths; reverted accidental main repo edits
- **Files affected:** studio/src-ui/src/types/chat.ts, studio/src-ui/src/components/chat/MentionChipDisplay.tsx

**3. [Rule 2 - Missing critical] MentionChip "element" category**
- **Found during:** Task 1 design
- **Issue:** Plan requires inserting @element#id chips but MentionChip.category union didn't include "element". CATEGORY_ICONS record in MentionChipDisplay would cause TypeScript error.
- **Fix:** Added "element" to category union in types/chat.ts; added Crosshair icon mapping in MentionChipDisplay.tsx
- **Files modified:** studio/src-ui/src/types/chat.ts, studio/src-ui/src/components/chat/MentionChipDisplay.tsx

## Verification

- 15/15 tests passing (8 element picker + 7 surgical regen)
- TypeScript: zero type errors (`npx tsc --noEmit`)
- All 4 TDD gate commits present (2x RED, 2x GREEN)

## TDD Gate Compliance

1. `test(08-06)` commit `07c0748` exists (RED gate - element picker)
2. `feat(08-06)` commit `83a540e` exists after it (GREEN gate - element picker)
3. `test(08-06)` commit `dc91123` exists (RED gate - surgical regen)
4. `feat(08-06)` commit `4e9151b` exists after it (GREEN gate - surgical regen)

All TDD gates satisfied.

## Known Stubs

None. All features are fully wired:
- Element picker inserts real @element#id chips into composer via useComposerStore
- Surgical regen prefills real composer text via useComposerStore.setText()
- Both features depend on parent wiring (ArtifactPane passing picker props to renderers) which is an integration concern, not a stub

## Self-Check: PASSED

All 7 created files verified present on disk. All 4 commit hashes verified in git log.
