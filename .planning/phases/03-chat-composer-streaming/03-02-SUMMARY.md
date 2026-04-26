---
phase: "03-chat-composer-streaming"
plan: "02"
subsystem: "studio-ui/chat"
tags: [composer, textarea, keyboard-shortcuts, zustand, tauri-dialog, shadcn]
dependency_graph:
  requires: ["03-01"]
  provides: ["Composer", "AttachmentPreview", "ModelPickerPill", "ChatPane-wired"]
  affects: ["studio/src-ui/src/components/chat/**", "studio/src-ui/src/components/layout/ChatPane.tsx", "studio/src-ui/src/components/layout/Shell.tsx"]
tech_stack:
  added: ["@tauri-apps/plugin-dialog (file picker)"]
  patterns: ["controlled textarea + Zustand", "auto-grow via scrollHeight measurement", "send/stop swap via useStreamStore selector"]
key_files:
  created:
    - "studio/src-ui/src/components/chat/Composer.tsx"
    - "studio/src-ui/src/components/chat/AttachmentPreview.tsx"
    - "studio/src-ui/src/components/chat/ModelPickerPill.tsx"
    - "studio/src-ui/src/components/chat/index.ts"
  modified:
    - "studio/src-ui/src/components/layout/ChatPane.tsx"
    - "studio/src-ui/src/components/layout/Shell.tsx"
decisions:
  - "TooltipProvider added to Shell.tsx at app root so all Tooltip descendants work without per-site wrapping"
  - "Global Cmd+Shift+. stop shortcut uses window.addEventListener in a useEffect with empty deps — reads store via getState() to avoid stale closure"
  - "@ mention menu triggered from onChange (not onKeyDown) so character is already in value before menu positioning logic fires"
  - "File mimeType validated against IMAGE_MIME_TYPES allowlist and extension validated against FILE_EXTENSIONS before addAttachment call (T-03-04)"
metrics:
  duration: "~25 min"
  completed: "2026-04-25"
  tasks_completed: 2
  tasks_total: 3
  files_created: 4
  files_modified: 2
---

# Phase 03 Plan 02: Composer Component Summary

One-liner: Auto-grow chat composer with Zustand state, send/stop button swap, file attachment via Tauri dialog, and three keyboard shortcuts wired into ChatPane.

## Tasks Completed

| Task | Name | Commit | Key files |
|------|------|--------|-----------|
| 1 | Build Composer, AttachmentPreview, ModelPickerPill | d24a55a | chat/Composer.tsx, chat/AttachmentPreview.tsx, chat/ModelPickerPill.tsx, chat/index.ts, layout/Shell.tsx |
| 2 | Wire Composer into ChatPane | 23da94b | layout/ChatPane.tsx |
| 3 | Visual verification (checkpoint) | — | awaiting human |

## What Was Built

**Composer.tsx** (169 lines):
- Controlled textarea bound to `useComposerStore().text` via `setText`
- Auto-grow: `style.height = 'auto'` then `Math.min(scrollHeight, 280)px` on every `text` change; switches `overflow-y` to `auto` when capped
- Placeholder rotation: 3 strings cycling on `setInterval(8000)`, paused while focused or text is non-empty
- Send/Stop button: reads `useStreamStore((s) => s.state)` reactively; idle → 40×40 accent circle with `ArrowUp`; streaming → bg-raised + destructive border + `Square`; 80ms transition via `--duration-instant`
- Keyboard shortcuts: `Cmd+Enter` → `handleSend()`, `ArrowUp` on empty → populate from last user message, `/` on empty → `setSlashMenuOpen(true)`, `Backspace` on empty with chips → `removeChip` last, `@` detected in `onChange` → `setMentionMenuOpen(true)`
- Global `Cmd+Shift+.` → `useStreamStore.getState().interrupt()` via `window.addEventListener` in `useEffect`
- File picker: `@tauri-apps/plugin-dialog` `open()` with IMAGE + FILE_EXTENSIONS filter; validates mimeType + extension against allowlists before `addAttachment()` (T-03-04 mitigation)
- `handleSend()`: reads store via `getState()` to avoid stale closure, calls `useMessageStore.getState().addUserMessage()`, then `reset()`
- Mention chip region rendered above textarea when `mentionChips.length > 0`

**AttachmentPreview.tsx** (90 lines):
- Reads `useComposerStore().attachments` reactively
- Images: 64×64 thumbnails with `object-cover`, hover-reveal close button, warning border at 9/10 image cap
- Files: compact chip with `FileText` icon + filename + close
- Returns null when empty; fade-in 150ms animation

**ModelPickerPill.tsx** (46 lines):
- Static "Auto" pill with cost-tier indicator circle
- shadcn `Tooltip` wrapping — tooltip text: "Model switching available in a future update"

**ChatPane.tsx** updated:
- Imports `<Composer />` replacing Phase 2 static placeholder
- `useMessageStore` subscription drives empty-state conditional (editorial "What do you want to create?" / MessageList slot)
- `overflow-y-auto` on messages area preparing for Plan 03-03 MessageList

**Shell.tsx** updated (deviation):
- Added `TooltipProvider` wrapping the entire layout — required for shadcn Tooltip to function

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Missing Critical Functionality] Added TooltipProvider to Shell.tsx**
- **Found during:** Task 1 (ModelPickerPill uses shadcn Tooltip)
- **Issue:** shadcn `Tooltip` silently fails without a `TooltipProvider` ancestor. No `TooltipProvider` existed anywhere in the tree.
- **Fix:** Imported `TooltipProvider` from `@/components/ui/tooltip` and wrapped Shell layout content
- **Files modified:** `studio/src-ui/src/components/layout/Shell.tsx`
- **Commit:** d24a55a

## Known Stubs

| Stub | File | Reason |
|------|------|--------|
| `setSlashMenuOpen(true)` with no menu rendered | Composer.tsx | Slash menu popover wired in Wave 2 (Plan 03-03 per CONTEXT.md) |
| `setMentionMenuOpen(true)` with no menu rendered | Composer.tsx | @mention menu wired in Wave 2 |
| `attachment.size = 0` | Composer.tsx | Real size requires `@tauri-apps/plugin-fs` stat call — wired in Wave 2 |
| IPC `send_message` call commented out in `handleSend` | Composer.tsx | Backend IPC wired in Plan 04 per plan spec |

These stubs do not prevent the plan's goal: the composer renders, accepts input, dispatches to message store, and the send/stop button swap is functional.

## Threat Surface Scan

No new network endpoints or auth paths introduced. Mitigations applied:

| Threat ID | Mitigation Applied |
|-----------|-------------------|
| T-03-03 | `Math.min(scrollHeight, MAX_TEXTAREA_HEIGHT)` caps growth at 280px |
| T-03-04 | `IMAGE_MIME_TYPES` + `FILE_EXTENSIONS` allowlist checked before `addAttachment()` |
| T-03-05 | `MAX_IMAGE_ATTACHMENTS=10` enforced inside store's `addAttachment()` |

## Self-Check: PASSED

- FOUND: studio/src-ui/src/components/chat/Composer.tsx
- FOUND: studio/src-ui/src/components/chat/AttachmentPreview.tsx
- FOUND: studio/src-ui/src/components/chat/ModelPickerPill.tsx
- FOUND: studio/src-ui/src/components/chat/index.ts
- FOUND: studio/src-ui/src/components/layout/ChatPane.tsx
- FOUND: studio/src-ui/src/components/layout/Shell.tsx
- FOUND commit: d24a55a (Task 1)
- FOUND commit: 23da94b (Task 2)
- TypeScript: clean (tsc --noEmit)
- Vite build: clean (291.73 kB JS, 1871 modules)
