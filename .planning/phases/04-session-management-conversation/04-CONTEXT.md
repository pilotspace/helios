# Phase 4: Session Management & Conversation - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Session lifecycle UI: sidebar with conversation list, session resume/fork via Lunaris, edit-to-branch with sibling navigation, copy/regenerate, auto-titling, history search, jump-to-bottom pill. Makes the Studio feel like a persistent workspace.

</domain>

<decisions>
## Implementation Decisions

### Session Sidebar
- 280px default, collapsible to 56px icon rail (already wired in Shell.tsx Phase 2)
- Time groupings: Pinned · Today · Yesterday · Last 7 days · Last 30 days · Older
- Virtualized list via @tanstack/react-virtual for performance with many sessions
- Projects as folders with shared instructions
- Hover reveals rename/pin/delete icons; right-click for full context menu
- AI-generated titles after 50 tokens of input (never first user message)

### Session Resume & Fork
- Resume: `session_resume(session_id)` IPC → LunarisPort::recall() → reconstruct messages in HLC order → emit session_resumed event
- Fork: new session_id with HLC range query of parent. Creates branch from any conversation turn.
- Backend in session.rs IPC commands

### Edit-to-Branch
- Click edit icon on any user message → composer pre-fills with that message text
- Sending creates a sibling branch (non-destructive)
- Branch navigation: `◀ 2/3 ▶` arrows visible on branched messages
- Regenerate = create sibling variant (non-destructive)

### Conversation Actions
- Copy response as Markdown (button on every assistant message)
- Regenerate response as sibling branch
- Session rename on hover from sidebar
- Cmd+F searches sessions; Cmd+Shift+O new chat

### Jump-to-Bottom
- Floating pill appears when scrollTop > 100px from bottom during streaming
- Shows unread count badge
- Smooth scroll on click

### Claude's Discretion
- Session storage format for sidebar metadata (Lunaris vs local cache)
- Virtualization threshold (when to activate virtual scrolling)
- Branch tree data structure
- Auto-title generation approach (Haiku summary vs first-50-token extraction)

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/components/layout/Sidebar.tsx` — Phase 2 placeholder with collapse toggle
- `studio/src-ui/src/components/layout/Shell.tsx` — sidebar slot already wired
- `studio/src-ui/src/stores/message-store.ts` — useMessageStore with session-scoped messages
- `studio/src-ui/src/components/chat/MessageList.tsx` — scroll container with JumpToBottom
- `studio/src-ui/src/components/chat/MessageBubble.tsx` — user/assistant rendering
- `studio/src-tauri/src/ipc/session.rs` — session IPC stubs (start, resume, list, fork)
- `studio/src-tauri/src/app_state.rs` — SessionManager stub

### Integration Points
- Sidebar.tsx → replace placeholder with SessionList component
- session.rs → implement list_sessions, resume_session, fork_session, rename_session
- MessageBubble.tsx → add edit/copy/regenerate/branch-nav buttons
- useMessageStore → add branch navigation state

</code_context>

<specifics>
## Specific Ideas

- Use @tanstack/react-virtual for sidebar session list virtualization
- Branch model: each message has optional `parent_id` and `sibling_ids` array
- Auto-title: use the engine's mock model to generate titles (real model in Phase 5)

</specifics>

<deferred>
## Deferred Ideas

- Show-tree toggle (compact vertical dagre graph) — v1.1
- Per-turn checkpoints with rewind — Phase 10 (Agent Surface)
- Message footer with fork-from-here — handled here as part of branching

</deferred>
