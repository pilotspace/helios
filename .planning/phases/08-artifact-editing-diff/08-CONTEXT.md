# Phase 8: Artifact Editing & Diff - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Enable direct inline editing of artifacts, surgical AI regeneration of selected text, version history browsing with diff view, and per-hunk accept/reject. The category-defining wedge feature where no competitor has shipped real diff with accept/reject on AI-generated artifacts.

</domain>

<decisions>
## Implementation Decisions

### Inline Editing
- Code artifacts: Monaco Editor switches from readOnly to editable on click
- Markdown artifacts: TipTap switches from view to edit mode
- Manual edits create a new MVCC version with `created_by: User`
- Helios respects manual edits on next AI invocation (does not overwrite)
- Autosave after 2s of inactivity, promotes to named version with one click

### Element Picker (HTML/React)
- Hover highlights DOM elements with crosshair cursor in sandboxed iframe
- Click inserts `@element#id` chip into composer
- Communication via postMessage between iframe and parent
- Only available in Preview mode (not Code mode)

### Surgical Regeneration
- Highlight text in Code view, right-click → "Ask Helios to rewrite"
- Sends only the selected lines + surrounding context to the model
- Result replaces only the selected range (not the entire artifact)
- Creates a new MVCC version with the surgical edit

### Version Timeline
- Up to 5 recent versions as tabs in a horizontal strip
- Collapsed "History" strip for older versions (click to expand)
- Each version shows: number, created_by (Agent/User), timestamp
- Click any version to view it (read-only if not latest)

### Diff View
- Side-by-side for >10 line changes
- Inline hunks for smaller changes
- Per-hunk accept/reject buttons
- Accept applies the hunk; reject reverts it
- Uses DiffHunk from helios-tools-artifact (Phase 6)

### Export
- Download as file (native save dialog via tauri-plugin-dialog)
- Copy to clipboard
- Save to project directory (tauri-plugin-fs)

### Error Recovery
- Runtime error in preview: inline red-border banner with stack trace
- "Fix with Helios" button sends error context to agent
- "Revert to last working version" rolls back to previous MVCC version

### Claude's Discretion
- Autosave debounce timing
- Diff algorithm for per-hunk display (reuse Phase 6 diff_lines or Monaco's built-in diff)
- Element picker implementation details (postMessage protocol)
- Surgical regeneration context window size

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/components/artifact/renderers/CodeRenderer.tsx` — Monaco (Phase 7, currently readOnly)
- `studio/src-ui/src/components/artifact/renderers/MarkdownRenderer.tsx` — TipTap (Phase 7)
- `studio/src-ui/src/components/artifact/renderers/HtmlRenderer.tsx` — sandboxed iframe (Phase 7)
- `studio/src-ui/src/components/artifact/renderers/ReactRenderer.tsx` — sandboxed iframe (Phase 7)
- `studio/src-ui/src/components/artifact/renderers/ErrorBanner.tsx` — error display (Phase 7)
- `studio/src-ui/src/components/artifact/TopChrome.tsx` — version pill, action cluster (Phase 7)
- `studio/src-ui/src/stores/artifact-store.ts` — artifact state with tab management (Phase 7)
- `crates/helios-tools-artifact/src/diff.rs` — diff_lines algorithm (Phase 6)
- `crates/helios-tools-artifact/src/port.rs` — ArtifactPort for version creation (Phase 6)

### Integration Points
- CodeRenderer → switch readOnly flag based on editing state
- MarkdownRenderer → switch TipTap editable prop
- TopChrome → add version timeline strip
- ArtifactPane → add diff view toggle
- artifact-store → add version history, diff state, editing state
- use-event-stream → handle artifact version events

</code_context>

<specifics>
## Specific Ideas

- Monaco's built-in diff editor for side-by-side view (MonacoDiffEditor)
- TipTap's collaboration extension pattern for edit tracking
- postMessage protocol for element picker: parent sends "highlight-enable", iframe sends "element-selected"

</specifics>

<deferred>
## Deferred Ideas

- Real-time collaborative editing (v2.0)
- AI-suggested edits with ghost text (v1.1)
- Undo/redo across versions (v1.1)

</deferred>
