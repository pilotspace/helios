---
phase: 03-chat-composer-streaming
plan: "05"
subsystem: studio-ui
tags: [slash-menu, cmdk, popover, composer, CHAT-02]
dependency_graph:
  requires: [03-02]
  provides: [slash-command-menu]
  affects: [Composer.tsx]
tech_stack:
  added: []
  patterns: [cmdk-popover, radix-popover-anchor]
key_files:
  created:
    - studio/src-ui/src/components/chat/SlashMenu.tsx
  modified:
    - studio/src-ui/src/components/chat/Composer.tsx
    - studio/src-ui/src/components/chat/index.ts
decisions:
  - "PopoverAnchor on composerWrapperRef (outer div) so popover opens above full chrome, not just textarea"
  - "setTimeout defers setSlashMenuOpen so '/' is inserted into textarea before menu opens"
  - "Phase 3 stub: selection clears '/' prefix — real command dispatch in respective phases"
metrics:
  duration: "15 min"
  completed: "2026-04-25"
  tasks_completed: 2
  files_changed: 3
---

# Phase 03 Plan 05: Slash Command Menu Summary

**One-liner:** cmdk Command inside Radix Popover anchored to the composer wrapper — 8 grouped slash commands with fuzzy search, keyboard navigation, and Esc-leaves-slash behaviour.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | Build SlashMenu component | 7f4b881 | SlashMenu.tsx (created) |
| 2 | Integrate SlashMenu into Composer | 7f4b881 | Composer.tsx, index.ts |

## What Was Built

**SlashMenu.tsx** — 130-line component wrapping shadcn `Command` + `Popover`:
- `PopoverAnchor` refs the outer composer wrapper div so the popover opens above the entire composer chrome (not just the textarea)
- `side="top" align="start" sideOffset={8}` — positions above, left-aligned per UI-SPEC
- 420px width, max 320px height, warm-dark tokens (`--color-bg-raised`, `--color-border-subtle`)
- `cmdk` `shouldFilter` + `loop` — native fuzzy search and wrap-around navigation
- 8 slash commands from `SLASH_COMMANDS` constant grouped into `commands`, `prompts`, `agents`, `recent`
- Each item: `/` prefix icon (16px) + command name + description right-aligned
- Keyboard: Esc → `onClose()`; Backspace on empty search → `onClose()`; Enter/arrow → cmdk native
- `onInteractOutside` closes on click-away

**Composer.tsx** changes:
- Added `composerWrapperRef: useRef<HTMLDivElement>` attached to the chrome div
- Added `isSlashMenuOpen` selector from store
- `"/" && text === ""` handler now uses `setTimeout(() => setSlashMenuOpen(true), 0)` to let the character be inserted first
- `<SlashMenu>` renders before the chrome div (inside the outer wrapper), anchored to the chrome

## Deviations from Plan

None — plan executed exactly as written.

## Known Stubs

| Stub | File | Line | Reason |
|------|------|------|--------|
| `onSelect` clears "/" and logs | SlashMenu integration in Composer.tsx | ~295 | Phase 3: real command dispatch wired in later phases per CONTEXT.md |

## Self-Check: PASSED

- [x] `studio/src-ui/src/components/chat/SlashMenu.tsx` exists
- [x] `npx tsc --noEmit` passes
- [x] `pnpm build` passes
- [x] Commit 7f4b881 exists
