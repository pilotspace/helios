---
phase: 07-artifact-pane-renderers
plan: 05
subsystem: studio-ui
tags: [renderers, iframe, dompurify, mermaid, esbuild, worker, sandbox]
dependency_graph:
  requires: [07-02]
  provides: [HtmlRenderer, SvgRenderer, MermaidRenderer, ReactRenderer, PreviewCodeToggle, ErrorBanner, esbuild-worker]
  affects: [RendererRouter, TopChrome]
tech_stack:
  added: [dompurify, "@types/dompurify", mermaid, esbuild-wasm]
  patterns: [sandboxed-iframe-srcdoc, dompurify-svg-sanitization, web-worker-transpilation, debounced-rebuild, postMessage-error-bridge]
key_files:
  created:
    - studio/src-ui/src/components/artifact/renderers/PreviewCodeToggle.tsx
    - studio/src-ui/src/components/artifact/renderers/ErrorBanner.tsx
    - studio/src-ui/src/components/artifact/renderers/HtmlRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/SvgRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/MermaidRenderer.tsx
    - studio/src-ui/src/components/artifact/renderers/ReactRenderer.tsx
    - studio/src-ui/src/workers/esbuild-worker.ts
  modified:
    - studio/src-ui/package.json
    - pnpm-lock.yaml
decisions:
  - "Used pnpm (not npm) for dependency installation -- worktree uses pnpm-workspace.yaml at root"
  - "Inline pre code view fallback instead of importing CodeRenderer -- Plan 07-04 (parallel wave) owns CodeRenderer.tsx; importing would create merge conflict"
  - "DOMPurify sanitization via template + appendChild pattern for safe DOM placement"
  - "esbuild-wasm WASM loaded from CDN (unpkg) -- avoids bundling 10MB+ WASM binary"
  - "ReactRenderer uses postMessage bridge for iframe runtime error capture"
  - "Mermaid render IDs include artifact ID + counter to prevent stale render collisions"
  - "sandbox allow-scripts allow-same-origin on HTML/React iframes -- required for React DOM access (documented in threat model)"
metrics:
  duration: 783s
  completed: 2026-04-25T22:25:51Z
  tasks: 2/2
  files: 9
---

# Phase 07 Plan 05: Sandbox-Based Renderers (HTML, React/JSX, SVG, Mermaid) Summary

Four lazy-loadable renderers with sandboxed iframe / DOMPurify isolation, esbuild Web Worker for JSX transpilation, Helios dark-themed mermaid diagrams, shared PreviewCodeToggle segmented control, and ErrorBanner with "Fix with Helios" CTA.

## Task Results

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | PreviewCodeToggle + ErrorBanner + npm deps | 5b93866 | PreviewCodeToggle.tsx, ErrorBanner.tsx, package.json, pnpm-lock.yaml |
| 2 | HTML + SVG + Mermaid + React/JSX renderers | 2fccbe4 | HtmlRenderer.tsx, SvgRenderer.tsx, MermaidRenderer.tsx, ReactRenderer.tsx, esbuild-worker.ts |

## Implementation Details

### PreviewCodeToggle (PreviewCodeToggle.tsx)

Radix-style segmented control with two segments ("Preview" / "Code"). 28px height, role="radiogroup" with role="radio" children, 120ms cubic-bezier(0.22, 1, 0.3, 1) transitions. Selected segment: --bg-raised fill, --fg-primary text, 1px inset --border-strong ring. Inactive: transparent, --fg-secondary. Exported as both named and default.

### ErrorBanner (ErrorBanner.tsx)

Runtime error display with 2px solid --error border, 12px radius, 16px padding, 15% alpha --error background. AlertCircle icon + kind-specific heading + collapsed stack trace (max 5 lines, "Show more" toggle). "Fix with Helios" accent-fill 28px CTA dispatches helios:fix-error CustomEvent. Optional "Revert to last working version" ghost button. 200ms slide-down animation.

### HtmlRenderer (HtmlRenderer.tsx, 100 lines)

Preview: sandboxed iframe (sandbox="allow-scripts allow-same-origin") with srcdoc, white background, no border, full bleed. Code: inline pre fallback. 1MB content limit. Load errors caught via onError and displayed in ErrorBanner. Threat mitigations: T-07-10.

### SvgRenderer (SvgRenderer.tsx, 120 lines)

Preview: DOMPurify.sanitize with svg profile, ADD_TAGS: ["use"], FORBID_ATTR: ["xlink:href"]. Sanitized SVG injected via template element + appendChild (safe DOM placement). Container: overflow auto, centered, --bg-raised background. Code: inline pre fallback. 500KB content limit. Threat mitigations: T-07-11.

### MermaidRenderer (MermaidRenderer.tsx, 164 lines)

Lazy-loaded mermaid-js with dark theme config mapped to Helios tokens (primaryColor: #E8833A, background: #0F0E0D, etc.). Once-only mermaid.initialize(). Renders via async mermaid.render() (v10+ API returning Promise). Output SVG sanitized with DOMPurify svg profile before DOM injection via template + appendChild. Render ID tracking (artifactId + counter) prevents stale renders. --bg-deep background. Code: inline pre fallback with language="markdown". 500KB content limit. Threat mitigations: T-07-12.

### ReactRenderer (ReactRenderer.tsx, 254 lines)

esbuild Web Worker initialized lazily on mount. Content changes trigger debounced (400ms) postMessage to Worker. Worker response: transpiled ESM code injected into sandboxed iframe srcdoc with CDN React 19 + ReactDOM 19 runtime. "Building..." overlay with 16px spinner during transpilation. Runtime errors inside iframe caught via postMessage bridge (parent.postMessage from iframe error handler). Build errors show ErrorBanner in preview region only. White iframe background. Code: inline pre fallback. 500KB content limit (build blocked if exceeded). Threat mitigations: T-07-13, T-07-14.

### esbuild-worker.ts (80 lines)

Web Worker using esbuild-wasm. Once-only esbuild.initialize() with CDN WASM URL. Listens for { code: string } messages, calls esbuild.transform(code, { loader: 'jsx', format: 'esm', target: 'es2020' }), posts back { output: string } or { error: string }.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Inline code view fallback instead of CodeRenderer import**
- **Found during:** Task 2
- **Issue:** Plan says import CodeRenderer for Code view, but CodeRenderer.tsx is owned by Plan 07-04 (same wave, parallel execution). Importing a non-existent file would break tsc; creating it would cause merge conflict.
- **Fix:** Each renderer uses an inline pre+code fallback for code view. Comment in each file documents that CodeRenderer from 07-04 will replace this after merge.
- **Files modified:** HtmlRenderer.tsx, SvgRenderer.tsx, MermaidRenderer.tsx, ReactRenderer.tsx

**2. [Rule 3 - Blocking] pnpm instead of npm for dependency installation**
- **Found during:** Task 1
- **Issue:** Plan says `pnpm add` but worktree node_modules had broken symlinks when using npm. Root pnpm-workspace.yaml requires pnpm.
- **Fix:** Used pnpm install from workspace root, which correctly resolved all dependencies.
- **Files modified:** pnpm-lock.yaml

## Decisions Made

1. **Inline code view fallback**: pre+code instead of CodeRenderer import to avoid 07-04 merge conflict.
2. **pnpm workspace**: Dependency installation via pnpm (workspace root has pnpm-workspace.yaml).
3. **CDN WASM for esbuild**: Loading esbuild.wasm from unpkg CDN avoids bundling ~10MB binary.
4. **postMessage error bridge**: ReactRenderer listens for helios:react-error postMessage events from the iframe to capture in-iframe runtime JS errors (iframe onError only fires for load/network errors).
5. **Template + appendChild pattern**: SVG and Mermaid renderers use document.createElement("template") + template.content + appendChild to inject DOMPurify-sanitized content safely.
6. **Mermaid render ID tracking**: Uses artifactId + counter ref to prevent stale async renders from overwriting current content.

## Known Stubs

- **Code view fallback**: All four renderers use inline pre for code mode instead of Monaco-based CodeRenderer. Will be replaced when Plan 07-04 merges CodeRenderer.tsx.

## Threat Flags

None -- all security surfaces documented in plan threat model (T-07-10 through T-07-14) are implemented with specified mitigations.

## Verification

- tsc --noEmit: 0 errors
- All 7 grep acceptance criteria pass (both tasks)
- All min_lines requirements met: HtmlRenderer 100/30, ReactRenderer 254/50, SvgRenderer 120/20, MermaidRenderer 164/30

## Self-Check: PASSED

All 8 files exist on disk. Both commit hashes (5b93866, 2fccbe4) verified in git log.
