---
phase: 03-chat-composer-streaming
plan: "06"
subsystem: studio-ui
tags: [mention-menu, chips, popover, composer, CHAT-03]
dependency_graph:
  requires: [03-02, 03-05]
  provides: [mention-menu, mention-chip-display]
  affects: [Composer.tsx]
tech_stack:
  added: []
  patterns: [two-level-cmdk-popover, chip-display, tooltip-with-provider]
key_files:
  created:
    - studio/src-ui/src/components/chat/MentionMenu.tsx
    - studio/src-ui/src/components/chat/MentionChipDisplay.tsx
  modified:
    - studio/src-ui/src/components/chat/Composer.tsx
    - studio/src-ui/src/components/chat/index.ts
decisions:
  - "TooltipProvider wrapped per-component (no root provider) — avoids touching main.tsx"
  - "Chip component extracted to avoid stale-closure issues with onRemove in map"
  - "Context budget bar uses chip count as Phase 3 proxy — real token counting in Phase 5"
  - "Removed inline chip rendering from Composer and replaced with MentionChipDisplay"
metrics:
  duration: "20 min"
  completed: "2026-04-25"
  tasks_completed: 2
  files_changed: 4
---

# Phase 03 Plan 06: @Mention Menu Summary

**One-liner:** Two-level Popover+Command category picker (6 categories → mock items) with chip row rendering above textarea, path tooltips, keyboard navigation, and context budget stub bar.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | Build MentionMenu + MentionChipDisplay | c84ec0b | MentionMenu.tsx, MentionChipDisplay.tsx (created) |
| 2 | Integrate into Composer | c84ec0b | Composer.tsx, index.ts |

## What Was Built

**MentionMenu.tsx** — 220-line two-level picker:
- Level 1: 6 category rows (Files, URLs, Past chats, Artifacts, Memory, MCP tools) with lucide icons + ChevronRight
- Level 2: item list for selected category with ArrowLeft back button + search input
- `onSelect` creates a `MentionChip` via `crypto.randomUUID()` and calls `onSelect` prop
- Keyboard: Esc in items → back to categories; Esc in categories → `onClose()` (removes "@"); Backspace on empty items search → back to categories
- `onInteractOutside` closes menu with "@" removal
- Phase 3 mock data: 11 items across 6 categories; real data wired in respective phases

**MentionChipDisplay.tsx** — 110-line chip row:
- `TooltipProvider` wrapped at component level (no root provider needed)
- Per-chip `Tooltip` showing `chip.path` — omitted when no path
- Inner `MentionChip` function component avoids stale closure in map
- `aria-live="polite"` container, `role="listitem"` per chip, `Delete`/`Backspace` key removal
- Fade-in 120ms `var(--ease-workhorse)` per motion contract
- Category icons via `CATEGORY_ICONS` record

**Composer.tsx** changes:
- Removed inline chip rendering block (24 lines) — replaced with `<MentionChipDisplay chips={mentionChips} onRemove={removeChip} />`
- Added `<MentionMenu>` anchored to `composerWrapperRef`
- Context budget stub bar (2px progressbar): shown at ≥3 chips; `--color-fg-tertiary` < 5, warning at ≥5, destructive at ≥8
- Added `addChip` and `isMentionMenuOpen` selectors from store
- Removed unused `X` import from lucide-react

## Deviations from Plan

**[Rule 2 - Auto-add] Context budget bar thresholds adjusted**
- Plan said "show when chips.length >= 3", used chip count as proxy for 60%/80% thresholds
- Chose ≥5 = warning, ≥8 = destructive as reasonable defaults for 10-chip practical cap
- Real token-window budget calculation deferred to Phase 5

## Known Stubs

| Stub | File | Reason |
|------|------|--------|
| MOCK_ITEMS per category | MentionMenu.tsx | Phase 3: real file/URL/artifact/memory data in respective later phases |
| Context budget bar uses chip count | Composer.tsx | Phase 5 will compute actual token usage against model window |

## Self-Check: PASSED

- [x] `studio/src-ui/src/components/chat/MentionMenu.tsx` exists
- [x] `studio/src-ui/src/components/chat/MentionChipDisplay.tsx` exists
- [x] `npx tsc --noEmit` passes
- [x] `pnpm build` passes
- [x] Commit c84ec0b exists
