---
phase: 03-chat-composer-streaming
plan: "03"
subsystem: studio-ui
tags: [react, streaming, markdown, syntax-highlighting, chat]
dependency_graph:
  requires: [03-01]
  provides: [MessageList, MessageBubble, MarkdownRenderer, StreamingCaret, JumpToBottom]
  affects: [ChatPane, chat/index.ts]
tech_stack:
  added:
    - react-markdown@10.1.0
    - remark-gfm@4.0.1
    - rehype-highlight@7.0.2
    - highlight.js@11.11.1
  patterns:
    - React.memo with content comparison for streaming perf
    - isUserScrolledUp ref pattern for auto-scroll tracking
    - Incomplete table detection for streaming safety
    - keyframes injected via co-located style tag
key_files:
  created:
    - studio/src-ui/src/components/chat/MessageList.tsx
    - studio/src-ui/src/components/chat/MessageBubble.tsx
    - studio/src-ui/src/components/chat/MarkdownRenderer.tsx
    - studio/src-ui/src/components/chat/StreamingCaret.tsx
    - studio/src-ui/src/components/chat/JumpToBottom.tsx
  modified:
    - studio/src-ui/src/components/layout/ChatPane.tsx
    - studio/src-ui/src/components/chat/index.ts
    - studio/src-ui/package.json
    - pnpm-lock.yaml
decisions:
  - "Used highlight.js (sync) over Shiki (async/WASM) for streaming safety at 24ms batch intervals"
  - "rehype-raw intentionally excluded — all HTML in markdown escaped, not rendered (T-03-06)"
  - "react-markdown v10 uses default export (not named Markdown), confirmed at runtime"
  - "pulse-caret keyframes co-located via style tag inside StreamingCaret — avoids globals.css coupling"
metrics:
  duration: "~25 minutes"
  completed: "2026-04-25T10:45:09Z"
  tasks_completed: 2
  tasks_total: 2
  files_created: 5
  files_modified: 4
---

# Phase 03 Plan 03: MessageList Streaming Markdown Renderer Summary

Progressive markdown chat display with syntax highlighting, auto-scroll, streaming caret, and jump-to-bottom pill wired into ChatPane from useMessageStore.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | Install markdown rendering dependencies | ac94ec4 | package.json, pnpm-lock.yaml |
| 2 | Build MessageList, MessageBubble, MarkdownRenderer, StreamingCaret, JumpToBottom | e814563 | 5 new components + ChatPane + index.ts |

## What Was Built

### MarkdownRenderer.tsx
React.memo'd wrapper around react-markdown v10 with remark-gfm + rehype-highlight. Custom component renderers for: code blocks (Geist Mono, github-dark theme), inline code, anchors, tables, lists, blockquotes. During streaming, detects incomplete GFM table blocks (no `|---|` separator row yet) and defers them as raw text — preventing broken/empty table renders at 24ms batch intervals. `skipHtml=true` enforces T-03-06 XSS mitigation.

### StreamingCaret.tsx
2×16px accent-colored block cursor. `pulse-caret` keyframes injected via co-located `<style>` tag (stable module-level constant). Respects `prefers-reduced-motion: reduce` — animation disabled, static opacity-1 cursor instead.

### JumpToBottom.tsx
Floating `rounded-full` pill with ArrowDown (lucide-react, 14px) and "Jump to bottom" label. Opacity-based show/hide: 200ms `--ease-workhorse` in, 150ms `--ease-resize` out. `pointer-events: none` when hidden, `tabIndex=-1` to remove from tab order.

### MessageBubble.tsx
Discriminated rendering by `message.role`: user (right-aligned, plain text, attachment row), assistant (left, MarkdownRenderer + optional StreamingCaret, model badge, interrupted/error indicators), system (centered, tertiary color). `isLastAssistant` prop gates caret to only the actively streaming message.

### MessageList.tsx
Scroll container with `isUserScrolledUp` ref tracking. Auto-scroll fires on every `messages` array change (new ref per `appendChunk` flush). JumpToBottom pill appears when `distanceFromBottom > 100` AND `streamState === "streaming"`. `getLastAssistantIndex` reverse-scans to find streaming target. Empty state returns `null` — ChatPane owns hero text.

### ChatPane.tsx (wired, Rule 3 deviation)
Replaced placeholder `div` with `<MessageList />` for the non-empty branch. Hero text empty state preserved. `hasMessages` selector replaces full `messages` array subscription — minimizes re-renders.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Wired ChatPane.tsx**
- **Found during:** Task 2
- **Issue:** Plan's `files_modified` did not include `ChatPane.tsx`, but the must-have "Messages render in scrollable list" is unachievable without replacing the placeholder div with `<MessageList />`.
- **Fix:** Updated `ChatPane.tsx` to render `<MessageList />` when `hasMessages`, preserving hero text empty state.
- **Files modified:** `studio/src-ui/src/components/layout/ChatPane.tsx`
- **Commit:** e814563

**2. [Rule 2 - Missing Critical Functionality] Import highlight.js theme CSS**
- **Found during:** Task 2
- **Issue:** `rehype-highlight` emits `hljs-*` class names but no stylesheet was imported — syntax highlighting would render as flat unstyled text.
- **Fix:** Added `import "highlight.js/styles/github-dark.css"` inside `MarkdownRenderer.tsx`.
- **Files modified:** `studio/src-ui/src/components/chat/MarkdownRenderer.tsx`
- **Commit:** e814563

**3. [Rule 1 - Bug] react-markdown v10 default export**
- **Found during:** Task 2 TypeScript check
- **Issue:** Imported `{ Markdown }` as named export per `.d.ts` type signature, but runtime exports show it as the default export.
- **Fix:** Changed to `import Markdown from "react-markdown"`.
- **Files modified:** `studio/src-ui/src/components/chat/MarkdownRenderer.tsx`
- **Commit:** e814563

## Known Stubs

None — all components receive real data from `useMessageStore`. Model badge renders `message.model` from the store. Attachment thumbnails render `att.thumbnailUrl` when present.

## Threat Surface Scan

No new threat surface introduced beyond what was in the plan's threat model. `rehype-raw` not installed. `skipHtml=true` on all Markdown renders. `anchor` targets set to `_blank` with `rel="noopener noreferrer"`.

## Self-Check: PASSED

Files created:
- studio/src-ui/src/components/chat/MessageList.tsx: FOUND
- studio/src-ui/src/components/chat/MessageBubble.tsx: FOUND
- studio/src-ui/src/components/chat/MarkdownRenderer.tsx: FOUND
- studio/src-ui/src/components/chat/StreamingCaret.tsx: FOUND
- studio/src-ui/src/components/chat/JumpToBottom.tsx: FOUND

Commits:
- ac94ec4: install markdown deps — FOUND
- e814563: build MessageList components — FOUND

Build: `tsc --noEmit` clean, `vite build` passed.
