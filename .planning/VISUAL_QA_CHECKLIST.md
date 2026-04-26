# Visual QA Checklist — Helios Studio v1.0

**Run with:** `cargo tauri dev` from `studio/`
**Date:** _______________
**Tester:** _______________

## Instructions
Walk each screen. Mark Pass/Fail/Partial. Note issues in the Comments column.

| # | Screen | Pass/Fail/Partial | Comments |
|---|---|---|---|
| V1 | Empty state (first launch) — greeting, chips, BYOK card | | |
| V2 | Chat — streaming tokens, pulsing caret, stop button | | |
| V3 | Chat — two-pane with artifact tabs, resize handle | | |
| V4 | Artifact — Markdown rendering, code blocks, scroll | | |
| V5 | Artifact — React Preview, element picker | | |
| V6 | Artifact — Diff view, per-hunk colors, accept/reject | | |
| V7 | Version timeline — badge stack, restore action | | |
| V8 | Settings panel — left-nav, section slide, search | | |
| V9 | Command palette — fuzzy results, keyboard highlight | | |
| V10 | Memory citation chips — expand panel, source + timestamp | | |
| V11 | Agent — plan approval dialog, todo rail, cost ticker | | |
| V12 | Theme toggle — dark + light, contrast >=4.5:1 | | |

## Theme check
- [ ] Dark mode: bg #0F0E0D, accent #E8833A visible
- [ ] Light mode: bg #FAF8F4, accent #C06020 visible
- [ ] System-default detection works

## Animation check
- [ ] Settings section slide (200ms)
- [ ] Panel open animation (300ms fade+scale)
- [ ] Reduced motion: animations collapse to opacity-only
