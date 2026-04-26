# Phase 3: Chat Composer & Streaming - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous, codebase-mapped)

<domain>
## Phase Boundary

Build the core chat interaction loop — the primary surface users interact with. Includes the composer component, slash command menu, @mention system, file/image attachments, streaming text rendering with progressive markdown, and stop-generation with CancellationToken wiring. This is the foundation that all other UI phases build on.

</domain>

<decisions>
## Implementation Decisions

### Composer Component
- Bottom-anchored, max-width 768px, auto-grow to 280px then internal scroll
- Rounded 12px corners (warmer than Linear's 6px, less pill-y than Claude's 20px)
- Left-inside: Attach (+) button and @context chip region
- Right-inside: model picker pill, tool toggles, send/stop button
- Send button swaps to Stop icon IN PLACE during streaming (never move the button)
- Cmd+Enter sends, Shift+Enter inserts newline, Cmd+Shift+. stops
- Use controlled textarea with Zustand store for composer state

### Slash Menu
- Triggered by "/" at start of empty composer
- cmdk popover (420px wide, anchored to caret), fuzzy-matched
- Grouped sections: Commands · Prompts · Agents · Recent
- Esc leaves literal "/", Tab autocompletes
- Initial commands: /plan, /remember, /forget, /fork, /diff, /agent, /detach, /incognito

### @Mention Menu
- Triggered by "@" anywhere in composer
- Cursor's nested-category model: Files · URLs · Past chats · Artifacts · Memory · MCP tools
- Chips render inline, backspace-atomic, path shown on hover
- Token budget meter next to chip cluster when context exceeds 60%

### File/Image Attachments
- Images: paste, drag-drop, or + button. Up to 10 per message. 64x64 thumbnails above composer.
- Files: txt, md, pdf, csv. Extracted content shown in preview chip.

### Streaming Text Rendering
- 24ms token batching (~40fps) — not character-by-character (jank at high token rates)
- Progressive markdown rendering with Shiki incremental syntax highlighting
- Pulsing accent caret at stream tip (1s cycle)
- Tables deferred until markdown pipe-block closes
- "Jump to bottom" floating pill when scrollTop > 100px during streaming
- Reasoning tokens in collapsed "Thought for Xs" block (auto-opens first per session)

### Stop Generation
- Stop button replaces Send in place (same position, never moves)
- Server-side abort via CancellationToken::cancel() on the Rust backend
- Synthetic ToolResult::Error("Interrupted") for all in-flight tools (Claude Code invariant #1)
- Cmd+Shift+. keyboard shortcut

### Backend Integration
- Messages sent via Tauri invoke → session.send_message IPC command
- Responses streamed via Channel<StudioEvent> → TokenChunk events
- Zustand store: useMessageStore for conversation state, useStreamStore for streaming state
- TanStack Query NOT used for messages (they're streaming, not request/response)

### Claude's Discretion
- Specific markdown rendering library (react-markdown, remark-gfm, rehype-shiki, etc.)
- Composer auto-grow implementation (CSS resize, JS measurement, etc.)
- Slash menu command payloads (stubs for Phase 3, real wiring in later phases)
- @mention data fetching (stubs with mock data for Phase 3)

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/components/layout/Shell.tsx` — three-column layout with ChatPane placeholder
- `studio/src-ui/src/components/layout/ChatPane.tsx` — empty pane, ready for composer + message list
- `studio/src-ui/src/ipc/bindings.ts` — Specta-generated types including StudioEvent
- `studio/src-ui/src/ipc/index.ts` — typed IPC functions (commands.testStream exists)
- `studio/src-tauri/src/events/mod.rs` — StudioEvent enum with 13 variants
- `studio/src-tauri/src/events/bridge.rs` — AgentEvent-to-StudioEvent bridge
- `studio/src-tauri/src/ipc/session.rs` — session IPC commands (stubs)
- `studio/src-tauri/src/app_state.rs` — AppState with SessionManager, CancellationToken tree
- shadcn/ui components installed: button, input, dialog, popover, command, tooltip, badge, etc.
- Tailwind v4 with OKLCH tokens configured in tokens.css
- Geist Sans/Mono/Fraunces fonts loaded

### Established Patterns
- Zustand stores for state management (pattern established in Phase 2)
- Tauri Channel<StudioEvent> for streaming (established in Phase 2)
- IPC via tauri invoke() with typed bindings
- Design tokens in src/styles/tokens.css

### Integration Points
- ChatPane.tsx in Shell.tsx — replace placeholder with real composer + message list
- session.rs IPC — add send_message command that runs helios_engine::run()
- StudioEvent::TokenChunk — already defined, frontend needs to consume it
- CancellationToken in AppState.ActiveSession — already wired, needs stop command

</code_context>

<specifics>
## Specific Ideas

- Use cmdk (already installed with shadcn) for both slash menu and command palette
- react-markdown + remark-gfm + rehype-shiki for streaming markdown
- Shiki with @shikijs/transformers for incremental highlighting
- Consider using @tanstack/virtual for virtualized message list (long conversations)

</specifics>

<deferred>
## Deferred Ideas

- Ghost text completions (v1.1 — GHOST-01)
- Per-message model selector dropdown (v1.1 — CHAT-11)
- Message footer (copy, regenerate, branch, fork) — Phase 4 SESS/CHAT-08..10
- Reasoning tokens collapsed block (v1.1 — CHAT-16)

</deferred>
