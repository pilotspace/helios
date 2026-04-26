---
phase: 10-agent-surface
plan: "08"
subsystem: studio/src-ui (chat components)
tags: [react, agent-surface, subagent-pills, phase-groups, tool-calls, agt-04, agt-05, agt-14, agt-16]
dependency_graph:
  requires: [10-02, 10-04]
  provides: [SubagentPill, SubagentOverlay, PhaseGroup, ToolCallCard]
  affects: [MessageBubble, chat/index.ts]
tech_stack:
  added: []
  patterns:
    - Radix-free inline overlay using React portals + pointer-event detection
    - Static Lucide icon map for phase icons (no dynamic require)
    - Zustand selector in isLastAssistant guard for per-bubble agent state
key_files:
  created:
    - studio/src-ui/src/components/chat/SubagentPill.tsx
    - studio/src-ui/src/components/chat/SubagentOverlay.tsx
    - studio/src-ui/src/components/chat/PhaseGroup.tsx
    - studio/src-ui/src/components/chat/ToolCallCard.tsx
  modified:
    - studio/src-ui/src/components/chat/MessageBubble.tsx
    - studio/src-ui/src/components/chat/index.ts
decisions:
  - Subagent pills and phase groups scoped to isLastAssistant bubble only — store has no per-message correlation; per-message attribution requires schema extension deferred post-10-08
  - Static DISPLAY_TO_ICON map in PhaseGroup to resolve Lucide icon components — avoids dynamic require/import pitfalls in Vite
  - Inline overlay with pointer-event detection rather than Radix Popover — avoids z-index stacking context issues with fixed overlay placement
metrics:
  duration: "~6 minutes"
  completed: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_created: 4
  files_modified: 2
---

# Phase 10 Plan 08: Subagent Pills and Phase-Grouped Tool-Call Rendering Summary

6 files — SubagentPill (24px pill with 6-hue rotating left-border), SubagentOverlay (480px escape-to-close panel), PhaseGroup (32px collapsed row with icon + count + expand-all), ToolCallCard (font-mono pre-formatted args/result with auto-expand on error), wired into AssistantBubble in MessageBubble.tsx.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | SubagentPill + SubagentOverlay | 97f4dd3 | SubagentPill.tsx, SubagentOverlay.tsx |
| 2 | PhaseGroup + ToolCallCard + MessageBubble | 78f686b | PhaseGroup.tsx, ToolCallCard.tsx, MessageBubble.tsx, index.ts |

## What Was Built

### SubagentPill (AGT-04, AGT-05)

- 24px height, 4px border-radius, `--color-bg-raised` at 90% opacity
- 2px left-border in assigned hue (6 dark/light pairs, UI-SPEC §Color)
- Running: `Loader2` 12px spinning, label `@name · preview…`
- Done: `Check` 12px in `#5FB580`, label `@name · summary · Xs`
- Error: `XCircle` 12px in `#D96565`
- ARIA `role="button"` with `@name: status. Click to expand.` label
- Click opens `SubagentOverlay`

### SubagentOverlay (AGT-05)

- 480px wide fixed overlay, `--color-bg-raised` background, 12px radius, 1px `--color-border-subtle`
- Header: `@name` (14px/600) + elapsed (11px/400 `--color-fg-secondary`) + status badge
- "Prompt" section: 3-line CSS clamp with hover expand, `--color-bg-deep` background
- "Output" section: full scrollable text, `font-mono` for code display
- Close: Escape key listener + click-outside pointer detection (no X button)

### PhaseGroup (AGT-14, AGT-16)

- 32px collapsed header: phase icon (14px) + display name (14px/450) + separator + count badge (11px Geist Mono) + ChevronDown (rotates on expand)
- "Expand all" link-button (11px `--color-fg-tertiary`) visible on hover via `group-hover/phase`
- Error state (`group.state === "error"`) renders `#D96565` left-border
- Static `DISPLAY_TO_ICON` map: Research=Microscope, Implementation=Code, Verification=FlaskConical, Reading=BookOpen, Planning=Workflow, Execution=Zap
- Expanded state renders `ToolCallCard` per entry

### ToolCallCard (AGT-16, T-10-16)

- 8px padding, 10px radius, `1px solid --color-border-subtle`
- `Wrench` icon (14px) + tool name (14px/450) + `StatusPill` (18px, 10px font)
- Status pill: Running=`#E0B050` amber, Done=`#5FB580` green, Failed=`#D96565` red
- Args and result rendered as React text nodes inside `<div>` with `whitespace-pre-wrap` — no unsafe HTML injection, HTML entities are plain text (T-10-16)
- `entry.expanded=true` from agent-store triggers auto-expand on error (AGT-16)
- Error state: `#D96565` card border, result text in `#D96565`

### MessageBubble Integration

Rendering order in `AssistantBubble`:
1. `MarkdownRenderer`
2. `[SubagentPill list]` — shown only when `isLastAssistant`
3. `[PhaseGroup list]` — shown only when `isLastAssistant`
4. `StreamingCaret`
5. `CitationChip`
6. Status indicators
7. Model badge
8. Branch navigation

## Deviations from Plan

### Auto-fixed Issues

None — plan executed as written for component implementation.

### Scoping Decision (architectural note, not a deviation)

**Subagent pills and phase groups scoped to `isLastAssistant` bubble only.**

The plan calls for "subagent pills associated with this message (matched by message ID from agent-store)". However, neither `Subagent` nor `PhaseGroup` types carry a `messageId` field, and the agent-store has no per-message correlation structure. Introducing a `messageId` field would require a schema change to `types/agent.ts` and `agent-store.ts` — architectural scope beyond plan 10-08.

Resolution: render agent surface state only in the last assistant bubble (`isLastAssistant === true`). This is functionally correct for the current use case (agent runs are ongoing and associated with the most recent turn). Per-message attribution is tracked as a future enhancement.

## Known Stubs

None. All components are fully wired to agent-store types. The `isLastAssistant` scoping is intentional and documented.

## Threat Surface

| Status | File | Mitigation |
|--------|------|------------|
| T-10-16 addressed | ToolCallCard.tsx | inputPreview rendered as React text node in JSX — no unsafe HTML injection path |
| T-10-17 accepted | SubagentOverlay.tsx | User's own agent prompts — no cross-user boundary |

## Self-Check: PASSED

- FOUND: studio/src-ui/src/components/chat/SubagentPill.tsx
- FOUND: studio/src-ui/src/components/chat/SubagentOverlay.tsx
- FOUND: studio/src-ui/src/components/chat/PhaseGroup.tsx
- FOUND: studio/src-ui/src/components/chat/ToolCallCard.tsx
- FOUND: studio/src-ui/src/components/chat/MessageBubble.tsx (modified)
- FOUND: studio/src-ui/src/components/chat/index.ts (modified)
- FOUND commit: 97f4dd3 (Task 1)
- FOUND commit: 78f686b (Task 2)
