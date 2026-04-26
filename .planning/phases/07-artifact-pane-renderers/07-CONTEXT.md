# Phase 7: Artifact Pane & Renderers - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Build the artifact display surface: a right-side pane that opens when the agent creates an artifact, with the correct renderer per artifact kind. Supports multiple artifacts as tabs, drag-resizable gutter, detach to separate window, and 9 different renderers. The visual counterpart to Phase 6's tool pipeline.

</domain>

<decisions>
## Implementation Decisions

### Artifact Pane Layout
- Opens on right at 40% width when ArtifactCreated event fires
- Never auto-steers user scroll/focus in the chat pane
- Pin to 100% width button (hides chat)
- Drag-resizable gutter (reuses Phase 2 Gutter component pattern)
- Preferred width persisted per-project in local storage

### Tab Strip
- Up to 6 visible tabs with overflow dropdown for more
- Each tab: filetype icon + truncated title + close X
- Browser-style UX: click to switch, middle-click to close, drag to reorder
- Active tab has accent bottom border

### Renderers (9 kinds)
- **Code**: Monaco Editor (read-only in Phase 7, editable in Phase 8)
- **Markdown**: TipTap editor (read-only in Phase 7)
- **HTML**: Sandboxed iframe with srcdoc
- **React/JSX**: Sandboxed iframe with esbuild Worker for transpilation
- **SVG**: Direct embed with DOMPurify sanitization (XSS-safe)
- **Mermaid**: mermaid-js rendering to SVG
- **Python**: Pyodide Worker with stdout/chart inline rendering
- **JSON/YAML/TOML**: Monaco Editor with appropriate language mode
- **CSV**: Table view + chart view toggle (simple table, no charting library in v1)
- Preview/Code toggle for HTML, React, SVG, Mermaid

### Artifact Store Integration
- `useArtifactStore` Zustand store consuming ArtifactCreated/ArtifactUpdated events
- Artifacts fetched via ArtifactGet IPC (or direct from event payload for new ones)
- Tab state managed in artifact-store (openTabs, activeTabId)

### Content Size Limits (ART-19)
- Markdown: 200KB, Code: 500KB, HTML: 1MB, Image: 5MB, JSON/YAML/TOML: 500KB
- Enforce on display side; tool-side enforces 1MB ceiling (Phase 6)

### Detach to Window
- Cmd+Shift+D detaches artifact to separate Tauri WebViewWindow
- Detached window runs the same renderer component

### @artifact Mention
- `@artifact:[title]` in composer opens fuzzy picker over all session artifacts
- Selection inserts artifact reference chip

### Claude's Discretion
- Monaco vs CodeMirror for code editor
- TipTap vs Milkdown for markdown
- Whether to lazy-load heavy renderers (Monaco, Pyodide, mermaid-js)
- Tab overflow dropdown implementation
- Pyodide version and capabilities

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/components/layout/ArtifactPane.tsx` — Phase 2 placeholder
- `studio/src-ui/src/components/layout/Gutter.tsx` — Phase 2 drag-resize component
- `studio/src-ui/src/components/layout/Shell.tsx` — three-column layout with artifact slot
- `crates/helios-tools-artifact/` — Phase 6 artifact tools with ArtifactKind enum
- `studio/src-tauri/src/events/mod.rs` — StudioEvent::ArtifactCreated/ArtifactUpdated already defined
- `studio/src-ui/src/hooks/use-event-stream.ts` — event handler dispatch point

### Integration Points
- ArtifactPane.tsx — replace placeholder with real pane + tab strip + renderer
- use-event-stream.ts — handle ArtifactCreated/ArtifactUpdated events
- Composer @mention — add artifact category to mention menu

</code_context>

<specifics>
## Specific Ideas

- Lazy-load Monaco, Pyodide, mermaid-js via dynamic imports to keep initial bundle small
- Use @monaco-editor/react for Monaco integration
- Use DOMPurify for SVG/HTML sanitization before rendering
- Pyodide runs in a Web Worker to avoid blocking main thread

</specifics>

<deferred>
## Deferred Ideas

- Inline editing (Phase 8)
- Element picker for HTML/React (Phase 8)
- Version timeline (Phase 8)
- Real-time collaboration on artifacts (v2.0)

</deferred>
