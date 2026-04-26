---
phase: "08"
plan: "03"
subsystem: studio-ui
tags: [editing, monaco, tiptap, autosave, mvcc, art-06]
dependency_graph:
  requires: [08-01, 08-02]
  provides: [useArtifactEditing, EditingStateBadge, AutosaveIndicator, editable-renderers]
  affects: [08-04, 08-05, 08-06]
tech_stack:
  added: [turndown]
  patterns: [controller-extraction-for-testability, debounced-autosave, reentry-guard]
key_files:
  created:
    - studio/src-ui/src/hooks/use-artifact-editing.ts
    - studio/src-ui/src/hooks/__tests__/use-artifact-editing.test.ts
    - studio/src-ui/src/components/artifact/EditingStateBadge.tsx
    - studio/src-ui/src/components/artifact/AutosaveIndicator.tsx
  modified:
    - studio/src-ui/src/components/artifact/renderers/CodeRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/MarkdownRenderer.tsx
    - studio/src-ui/src/components/artifact/TopChrome.tsx
    - studio/src-ui/src/components/artifact/renderers/RendererRouter.tsx
    - studio/src-ui/package.json
decisions:
  - Extracted createEditingController from hook for testability without renderHook/testing-library
  - Used turndown for TipTap HTML-to-markdown (threat T-08-07 safe -- processes sanitized internal HTML)
  - Wired editing at RendererRouter level rather than each renderer individually
  - Preview-kind artifacts in Code view get CodeRenderer with editing props
metrics:
  duration: 738s
  completed: 2026-04-25T23:34:19Z
  tasks: 2/2
  files_created: 4
  files_modified: 5
---

# Phase 8 Plan 03: Inline Editing (ART-06) Summary

Editing lifecycle hook with 2s autosave, Monaco/TipTap writable mode toggles, and TopChrome editing indicators wired via RendererRouter.

## Tasks Completed

| Task | Name | Commit(s) | Key Files |
|------|------|-----------|-----------|
| 1 | useArtifactEditing hook + EditingStateBadge + AutosaveIndicator (TDD) | c379116 (RED), 992957a (GREEN) | use-artifact-editing.ts, EditingStateBadge.tsx, AutosaveIndicator.tsx |
| 2 | CodeRenderer + MarkdownRenderer editable mode + TopChrome wiring | 43a2a30 | CodeRenderer.tsx, MarkdownRenderer.tsx, TopChrome.tsx, RendererRouter.tsx |

## Implementation Details

### useArtifactEditing Hook

Core editing lifecycle hook providing: `isEditing`, `isSaving`, `startEditing`, `cancelEditing`, `handleContentChange`, `handleSave`.

- **createEditingController**: Extracted pure logic (no React hooks) for testability. Tests call this directly without needing `renderHook` or `@testing-library/react`.
- **Autosave**: 2000ms debounce timer, resets on each content change. Timer cleared on unmount.
- **Cmd+S**: Immediate save via IPC `artifactUpdate(artifactId, content, "user", null)`.
- **Escape**: Cancel editing, discard unsaved content.
- **Reentry guard (T-08-08)**: Autosave callback checks `getEditingState === "editing"` before firing; skips if already `"saving"`.
- **Error handling**: IPC error/rejection routes to `saveEditError`, transitions back to `"editing"` state.

### EditingStateBadge

Accent-colored badge showing "Editing" when `editingState` is `"editing"` or `"saving"`. Returns null when viewing. Styled per UI-SPEC: 13px Geist Sans, 450 weight, `--accent` background.

### AutosaveIndicator

Three visual states:
1. **Unsaved**: amber 6px dot (`--warning` color) when editing with unsaved content
2. **Saving**: 12px SVG spinner with 500ms rotation
3. **Saved**: green Lucide Check icon (`--success` color), visible for 2s then disappears

Respects `prefers-reduced-motion`: spinner animation disabled.

### CodeRenderer

- New props: `onEdit`, `onContentChange`, `onStartEditing` (all optional, backward compatible)
- `onEdit=true`: `readOnly: false`, `contextmenu: true`, `renderLineHighlight: "gutter"`, cursor line background `--accent-weak`
- Click in readOnly: Monaco `onMouseDown` triggers `onStartEditing`
- Cmd+Z/Y: Monaco native undo/redo (default behavior, no extra code)

### MarkdownRenderer

- New props: `onEdit`, `onContentChange`, `onStartEditing`, `onSave` (all optional, backward compatible)
- `onEdit=true`: TipTap `editable: true`, `onUpdate` fires HTML-to-markdown via turndown then calls `onContentChange`
- Content update guard: `setContent` skipped when `onEdit=true` to prevent clobbering user caret
- Click in non-editable: wrapper div `onClick` triggers `onStartEditing`
- `onBlur` triggers `onSave`
- Added `.tiptap-helios.ProseMirror-focused { outline: none }` style

### RendererRouter

- Broader `RendererProps` type with all editing props
- `supportsEditing` flag per kind (code, markdown, json = true; preview kinds = false)
- Editing wired at router level via `useArtifactEditing(tab.artifactId)`
- Preview-kind artifacts in Code view (`tab.previewMode === "code"`) get `LazyCodeRenderer` with editing props and appropriate language hint (html -> "html", react -> "typescriptreact")
- Fixes pre-existing TS type errors for HtmlRenderer/ReactRenderer component type assignments

### TopChrome

- Imports EditingStateBadge and AutosaveIndicator
- Renders both in the left zone after Preview/Code toggle with gap spacing
- Both receive `activeTab.artifactId`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] pnpm dependency resolution**
- **Found during:** Task 2
- **Issue:** Running `npm install turndown` broke pnpm symlinks in the worktree
- **Fix:** Removed node_modules, moved @types/turndown to devDependencies in package.json, ran `pnpm install`
- **Files modified:** package.json, pnpm-lock.yaml

**2. [Rule 3 - Blocking] Monaco editor type import unavailable**
- **Found during:** Task 2
- **Issue:** `import type { editor as monacoEditor } from "monaco-editor"` fails -- `monaco-editor` package not directly installed (transitive dep)
- **Fix:** Removed direct monaco-editor type import, used untyped ref for editor instance
- **Files modified:** CodeRenderer.tsx

## Known Issues

- **TipTap onBlur triggers save when clicking TopChrome buttons**: Clicking Copy/Download/Detach while editing a markdown artifact triggers an onBlur save. The reentry guard prevents double-save, but the UX is slightly unexpected (save on every click outside editor). Consider debouncing the blur-save or checking `relatedTarget` in a future plan.

## Known Stubs

None -- all data flows are wired to store and IPC.

## TDD Gate Compliance

- RED gate: c379116 (`test(08-03): add failing tests for useArtifactEditing hook`)
- GREEN gate: 992957a (`feat(08-03): implement useArtifactEditing hook, EditingStateBadge, AutosaveIndicator`)
- All 9 tests pass; 175 total suite tests pass with no regressions.

## Pre-existing Issues (Not Fixed)

- `marked` module has no type declarations (TS2307) -- transitive dep via mermaid/monaco-editor, not declared as direct dep. Pre-dates this plan.

## Self-Check: PASSED

- All 4 created files exist on disk
- All 3 commits (c379116, 992957a, 43a2a30) found in git log
- 175/175 tests pass (0 failures)
