---
phase: 07-artifact-pane-renderers
plan: 04
subsystem: studio-ui/renderers
tags: [renderer-router, monaco, tiptap, lazy-loading, tdd]
dependency_graph:
  requires: [07-02]
  provides: [RendererRouter, CodeRenderer, MarkdownRenderer, LoadingFallback, SizeLimitBanner]
  affects: [07-03, 07-05, 07-06]
tech_stack:
  added: ["@monaco-editor/react@4.7.0", "@tiptap/react@3.22.4", "@tiptap/starter-kit@3.22.4", "@tiptap/extension-code-block-lowlight@3.22.4", "marked@18.0.2", "dompurify@3.4.1"]
  patterns: [React.lazy+Suspense, pure-routing-function, DOMPurify-sanitization]
key_files:
  created:
    - studio/src-ui/src/components/artifact/renderers/RendererRouter.tsx
    - studio/src-ui/src/components/artifact/renderers/RendererRouter.test.tsx
    - studio/src-ui/src/components/artifact/renderers/CodeRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/MarkdownRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/LoadingFallback.tsx
    - studio/src-ui/src/components/artifact/renderers/index.ts
    - studio/src-ui/src/components/artifact/renderers/HtmlRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/ReactRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/SvgRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/MermaidRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/PythonRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/CsvRenderer.tsx
  modified:
    - studio/src-ui/package.json
    - pnpm-lock.yaml
decisions:
  - "Used pure function `resolveRenderer` + `pickRendererCase` for testability without @testing-library/react"
  - "Module-level lazy refs ensure stable identity across resolveRenderer calls"
  - "SizeLimitBanner co-located in LoadingFallback.tsx since both are lightweight non-renderer components"
  - "Removed deprecated @types/dompurify — dompurify v3 ships own types"
  - "Used `marked` (not react-markdown) for string-to-HTML conversion compatible with TipTap's setContent API"
metrics:
  duration: 12m29s
  completed: 2026-04-25T22:25:10Z
  tasks_completed: 2
  tasks_total: 2
  test_count: 20
  test_pass: 20
  files_created: 12
  files_modified: 2
---

# Phase 07 Plan 04: Renderer Router + Code/Markdown Renderers Summary

TDD-verified renderer dispatch routing all 9 artifact kinds to lazy-loaded components, with Monaco-based code display and TipTap markdown rendering using Helios design tokens.

## Task Completion

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 (RED) | RendererRouter dispatch tests | cf2762d | RendererRouter.test.tsx |
| 1 (GREEN) | RendererRouter + stubs + deps | f5ebf16 | RendererRouter.tsx, LoadingFallback.tsx, index.ts, 6 stub renderers, package.json |
| 2 | CodeRenderer (Monaco) + MarkdownRenderer (TipTap) | 5344eef | CodeRenderer.tsx, MarkdownRenderer.tsx, package.json |

## What Was Built

### RendererRouter (Task 1)

- **Pure routing function** `resolveRenderer(kind)` maps all 9 artifact kinds to `RendererConfig` containing lazy component ref, optional Monaco language, and preview toggle flag
- **State selector** `pickRendererCase(tab)` returns `"loading"` | `"size-limit"` | `"render"` based on content null-check and ART-19 size limits
- **SIZE_LIMITS** constant: markdown=200KB, code/json/react/svg/mermaid/python/csv=500KB, html=1MB
- **RendererRouter component** with three-path rendering: LoadingFallback, SizeLimitBanner, or Suspense-wrapped lazy renderer
- **LoadingFallback**: Lucide Loader2 spinner + "Loading renderer..." text
- **SizeLimitBanner**: amber warning banner with AlertTriangle icon and human-readable size display
- **Stub renderers** for html, react, svg (Plan 05) and mermaid, python, csv (Plan 06)

### CodeRenderer (Task 2)

- Monaco `@monaco-editor/react` with custom `helios-dark` theme extending VS Code Dark+
- Theme colors mapped to Helios tokens: bg=#0F0E0D, fg=#F5F1EB, line numbers=#6E6963, selection=#E8833A33
- Geist Mono 13px, line-height 1.6 ratio
- Read-only mode (Phase 8 enables editing)
- Minimap disabled, folding enabled, automaticLayout for pane resize
- Disabled: context menu, suggestions, parameter hints, code lens, occurrence highlight

### MarkdownRenderer (Task 2)

- TipTap `@tiptap/react` + StarterKit extensions, read-only mode
- Markdown-to-HTML conversion via `marked` library
- **DOMPurify sanitization** (threat T-07-09 mitigation) before passing to TipTap
- Helios typography: Fraunces H1 (28px/600), Geist Sans H2 (20px/600) and body (15px/400), Geist Mono code blocks (13px)
- Blockquote with --border-strong left border, links in --accent color
- Content reactivity via useEffect + editor.commands.setContent

## TDD Gate Compliance

- RED gate: `cf2762d` (test commit, all tests fail with "Cannot find module './RendererRouter'")
- GREEN gate: `f5ebf16` (implementation commit, all 20 tests pass)
- Task 2 builds on GREEN without breaking tests (20/20 pass at `5344eef`)

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Fixed Monaco lightbulb type error**
- **Found during:** Task 2 tsc --noEmit
- **Issue:** `lightbulb: { enabled: "off" }` incompatible with Monaco's `ShowLightbulbIconMode` enum type
- **Fix:** Removed lightbulb option entirely (read-only mode doesn't need it)
- **Files modified:** CodeRenderer.tsx
- **Commit:** 5344eef

**2. [Rule 1 - Bug] Fixed SIZE_LIMITS indexing type error in test**
- **Found during:** Task 2 tsc --noEmit
- **Issue:** `SIZE_LIMITS.code` returns `number | undefined` due to `Record<string, number>` indexing with noUncheckedIndexedAccess
- **Fix:** Added non-null assertion `SIZE_LIMITS.code!` in test
- **Files modified:** RendererRouter.test.tsx
- **Commit:** 5344eef

**3. [Rule 2 - Critical] Removed deprecated @types/dompurify**
- **Found during:** Task 2 pnpm install
- **Issue:** dompurify v3.4.1 ships its own TypeScript types; @types/dompurify is a deprecated stub
- **Fix:** Removed @types/dompurify, using dompurify's built-in types
- **Files modified:** package.json
- **Commit:** 5344eef

## Known Stubs

| File | Line | Reason | Resolved By |
|------|------|--------|-------------|
| HtmlRenderer.tsx | 1-18 | Stub placeholder | Plan 07-05 |
| ReactRenderer.tsx | 1-18 | Stub placeholder | Plan 07-05 |
| SvgRenderer.tsx | 1-18 | Stub placeholder | Plan 07-05 |
| MermaidRenderer.tsx | 1-18 | Stub placeholder | Plan 07-06 |
| PythonRenderer.tsx | 1-18 | Stub placeholder | Plan 07-06 |
| CsvRenderer.tsx | 1-18 | Stub placeholder | Plan 07-06 |

These stubs are intentional per plan design -- they provide the module targets for React.lazy imports and will be replaced with full implementations in Plans 05 and 06.

## Threat Flags

| Flag | File | Description |
|------|------|-------------|
| threat_flag: xss_mitigation | MarkdownRenderer.tsx | DOMPurify sanitization applied to all markdown-to-HTML output before TipTap ingestion (T-07-09) |

## Verification

- 20/20 routing tests pass (vitest)
- tsc --noEmit passes with zero errors
- All 5 acceptance criteria for Task 1 verified (grep checks)
- All 6 acceptance criteria for Task 2 verified (grep checks)

## Self-Check: PASSED

- 13/13 files exist on disk
- 3/3 commits found in git log (cf2762d, f5ebf16, 5344eef)
