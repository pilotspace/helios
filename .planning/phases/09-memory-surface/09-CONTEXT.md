# Phase 9: Memory Surface - Context

**Gathered:** 2026-04-26
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Surface memory as a visible, auditable, project-scoped feature. Users see exactly what memory was used in each response via inline citation chips, get toast-with-undo on every memory write, can manage their memory in Settings, recall past artifacts across sessions via @artifact mention, and toggle per-session incognito mode. Bi-temporal hover tooltips show when/recorded/superseded provenance. Security: only trusted settings sources can redirect Lunaris storage path.

This is the first phase where Lunaris integration becomes user-visible. Prior phases used MockMemoryPort or no memory at all. Phase 9 bridges the gap: backend IPC commands for memory CRUD, a Zustand memory-store consuming memory-related StudioEvents, and 8 UI components from the UI-SPEC.

</domain>

<decisions>
## Implementation Decisions

### Memory Scoping (MEM-S01)
- Memory scoped to Projects via `source LIKE 'helios:transcript/<project_id>/%'`
- Project identity: canonical git root (same as Claude Code's `sanitizePath(getAutoMemBase())`)
- Optional "Global memory" toggle in settings, off by default
- Backend: `MemoryPort::recall()` passes project scope filter; no cross-project leakage

### Incognito Mode (MEM-S02)
- Per-session toggle via `/incognito` slash command or Settings toggle
- When on: ghost icon + gray border on composer, `--incognito-tint` background
- Memory not written or read during incognito; ephemeral session ID not stored in project namespace
- State lives in session-store (not memory-store) — scoped to active session lifetime
- Composer visual treatment: 1px `--border-strong` full-perimeter border, Ghost icon from Lucide

### Citation Chips (MEM-S03, MEM-S04)
- Inline citation chip appears 8px below assistant reply when memory was used
- Data flow: `build_context()` → `AgentEvent::Recalled { hits: Vec<CitationHit> }` → Tauri IPC → citation chip
- CitationHit: `{ source_title, snippet, hlc_timestamp, relevance_score }`
- Chip shows: count + 2 preview titles, 28px height, `--accent-weak` hover
- Click expands to Citation Expansion Panel (480px floating panel) with full source quotes + "View source →" links
- "View source →" navigates to artifact version at that HLC via `as_of()` (opens artifact pane to that version)

### Memory Write Toast (MEM-S05)
- Every memory write fires a toast — no silent updates, no exceptions
- Toast: "Saved: [summary max 48 chars] · Undo · Manage"
- "Undo" reverts via `LunarisPort::delete()`, fires "Memory removed" toast (no undo-of-undo)
- "Manage" opens Settings → Memory panel
- Auto-dismiss: 6 seconds, max 3 visible stacked, sonner toast library (already in deps)

### Memory Settings Panel (MEM-S06)
- Settings → Memory: editable list, 44px row height, virtualized, search, per-Project pause/reset
- Inline edit: click text → Textarea, save on blur/Enter, cancel on Escape
- Delete: hover shows Trash2 icon, inline confirmation (not modal)
- "Reset project memory": destructive button with inline expansion confirmation
- Empty state: "No memories yet" heading

### Cross-Session Artifact Recall (MEM-S07)
- `@artifact` in composer triggers cmdk picker searching all past Project artifacts
- Search via `LunarisPort::recall()` RRF-hybrid — no separate API call
- Debounced 150ms, results show filetype icon + title + "Last used [date]"
- Selecting inserts `@artifact:[title]` chip (backspace-atomic)

### Bi-Temporal Tooltips (MEM-S08)
- Hover over memory entry metadata → tooltip with 3 rows:
  - "When it happened" (valid time)
  - "When recorded" (transaction time)
  - "Superseded" — date in `--warning` or "Active" in `--success`
- Radix Tooltip, 224px min-width, 150ms fade-in

### Memory Write Security (MEM-S09)
- Only trusted settings sources (user/enterprise) can redirect Lunaris storage path
- Project-committed config cannot override `autoMemoryDirectory`
- Settings UI: storage path field read-only when project override attempted
- Inline warning banner: "Memory storage path cannot be overridden by project settings."

### Backend Approach — Mock-First for Studio v1
- Phase 9 creates a `MemoryService` trait in `studio/src-tauri/src/services/` with in-memory implementation
- Mirrors the LunarisPort contract: `store()`, `recall()`, `delete()`, `list()`, `search()`
- Each memory entry: `{ id, content, summary, project_id, source, valid_time, transaction_time, superseded_at }`
- Real Lunaris wiring is a future milestone concern — Studio v1 ships with in-memory mock
- IPC commands: `memory_list`, `memory_search`, `memory_delete`, `memory_update`, `memory_toggle_incognito`, `memory_get_settings`, `memory_update_settings`

### Claude's Discretion
- In-memory store data structures (HashMap vs BTreeMap for time-ordered queries)
- Toast queue management (sonner handles stacking, but max-visible may need config)
- Citation chip animation implementation details
- cmdk integration for @artifact picker (extend existing @mention system from Phase 3)
- Memory write event emission point in the send_message flow

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/components/chat/Composer.tsx` — Phase 3 composer, needs incognito visual treatment
- `studio/src-ui/src/components/chat/MentionMenu.tsx` — Phase 3 @mention with cmdk, extend for @artifact
- `studio/src-ui/src/components/chat/MessageBubble.tsx` — Phase 3, citation chip placement point
- `studio/src-ui/src/stores/session-store.ts` — Phase 4 session state, incognito flag lives here
- `studio/src-ui/src/hooks/use-event-stream.ts` — event handler dispatch, needs Recalled/MemoryWritten handlers
- `studio/src-tauri/src/ipc/session.rs` — send_message flow, memory events emitted here
- `studio/src-tauri/src/app_state.rs` — AppState, add MemoryService
- `sonner` — already in package.json deps, use for toast-with-undo
- `@radix-ui/react-tooltip` — already in deps, use for bi-temporal tooltips

### Integration Points
- Composer.tsx → add incognito visual treatment (border, ghost icon, tint)
- MentionMenu.tsx → add @artifact category with LunarisPort recall
- MessageBubble.tsx → render citation chip below reply when citations present
- use-event-stream.ts → handle `recalled` and `memory_written` events
- session-store.ts → add `isIncognito` flag
- AppState → add `MemoryService` to shared state
- Settings panel → add Memory section (new route/tab)

</code_context>

<specifics>
## Specific Ideas

- Use sonner's `toast.custom()` for the memory write toast (full control over layout with accent left-border)
- Citation expansion panel as Radix Popover anchored to citation chip
- Memory settings list uses @tanstack/react-virtual (already in deps) for virtualization
- @artifact picker reuses the cmdk Popover pattern from Phase 3 MentionMenu
- Bi-temporal tooltip content fetched lazily on hover (not pre-loaded for every memory row)

</specifics>

<deferred>
## Deferred Ideas

- Real Lunaris backend integration (future milestone — Studio v1 ships with in-memory mock)
- Memory consolidation / fact merging (v1.1)
- AI-suggested memory edits (v1.1)
- Memory export/import (v1.1)
- Cross-project memory sharing beyond Global toggle (v2.0)

</deferred>
