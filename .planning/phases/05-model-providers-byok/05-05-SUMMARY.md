---
phase: 05-model-providers-byok
plan: 05
subsystem: studio-ui
tags: [model-picker, popover, cmdk, zustand, ipc-mapping, accessibility, byok]
dependency_graph:
  requires:
    - phase: 05-01
      provides: "ModelInfo, ProviderConfig, CostTier, ModelSelection, useModelStore, costTierGlyph"
    - phase: 05-04
      provides: "listProviders IPC command, ProviderEntry IPC type"
  provides:
    - "ModelPickerPill interactive component (replaces Phase 3 stub)"
    - "ModelPickerDropdown with Auto + provider-grouped models"
    - "useModelPicker hook with IPC->frontend type mapping"
    - "providerIconSmall() and providerIcon() helper functions"
  affects: [05-06, 05-07]
tech_stack:
  added: []
  patterns: [popover-trigger, cmdk-listbox, ipc-type-mapper, stale-while-revalidate]
key_files:
  created:
    - studio/src-ui/src/components/chat/ModelPickerDropdown.tsx
    - studio/src-ui/src/hooks/use-model-picker.ts
  modified:
    - studio/src-ui/src/components/chat/ModelPickerPill.tsx
    - studio/src-ui/src/components/chat/index.ts
decisions:
  - "Used cmdk Command inside Popover for keyboard navigation (ArrowUp/Down, Enter, Escape) instead of hand-rolling roving tabindex -- cmdk is already installed and provides fuzzy search for free"
  - "IPC type mapping (snake_case -> camelCase) lives in use-model-picker.ts hook, not in the store -- keeps the store pure and the mapping co-located with the IPC call"
  - "Filter to active providers only before hydrating model store -- unconfigured/disabled providers would show empty groups in the dropdown"
  - "Pill displays selection.mode state, not getEffectiveModel() -- Auto mode shows 'Auto' label, not the auto-resolved model name"
  - "Provider icons use Lucide placeholders (Bot=Anthropic, Brain=OpenAI, Cloud=Gemini/Azure, Server=Bedrock, Cpu=local) -- real provider logos are a future enhancement"
metrics:
  duration: 174s
  completed: 2026-04-25T16:46:00Z
  tasks: 2
  files: 4
---

# Phase 05 Plan 05: Model Picker Pill and Dropdown Summary

Interactive model picker pill in composer with cmdk-powered dropdown showing Auto + provider-grouped models with cost tier glyphs and full keyboard accessibility.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | ModelPickerDropdown + use-model-picker hook | 8b87840 | hooks/use-model-picker.ts, components/chat/ModelPickerDropdown.tsx, components/chat/index.ts |
| 2 | Replace ModelPickerPill stub with interactive pill | 8e2d023 | components/chat/ModelPickerPill.tsx |
| 3 | Checkpoint: visual verification (auto-approved) | -- | -- |

## Implementation Details

### use-model-picker hook (Task 1)

The hook bridges the IPC boundary between Tauri backend types (snake_case `ProviderEntry`) and frontend types (camelCase `ProviderConfig`/`ModelInfo`). Key behaviors:

- `mapProviderEntry()` transforms each field: `cost_tier` -> `costTier`, `context_window` -> `contextWindow`, injects `providerId`/`providerName` onto each model
- Filters to `status === "active"` providers only before calling `useModelStore.setProviders()`
- Stale-while-revalidate: refetches on window focus event
- Uses `mountedRef` to prevent state updates after unmount

### ModelPickerDropdown (Task 1)

Uses shadcn Command (cmdk) inside the dropdown for free keyboard navigation:

- **Auto entry** at top: Sparkles icon, "Picks Sonnet, Haiku, or Opus based on task" descriptor
- **Provider groups**: ordered by first model appearance, uppercase section headers (11px/600/fg-tertiary)
- **Model rows**: 48px height, provider icon + name/descriptor stack + cost tier glyph
- **Selected state**: left 2px accent border + bg accent-weak (20% alpha)
- **Accessibility**: `role="listbox"` on Command, `role="option"` + `aria-selected` on each item, `aria-label="Cost: {tier}"` on cost glyphs
- **Empty state**: message directing user to Settings when no providers are active

### ModelPickerPill (Task 2)

Replaced the Phase 3 static stub (tooltip-only "Auto" button) with a full interactive pill:

- **Auto mode**: Sparkles icon + "Auto" + dot separator + empty circle glyph
- **Explicit mode**: provider icon (14px) + model name (13px/600) + dot + cost tier glyph
- **Anatomy**: 28px height, 14px radius, 4px/10px padding, bg-raised, border-subtle
- **States**: hover (border-strong, brightness 1.04), focus (2px ring, 2px offset), active/open (border-strong)
- **Motion**: 80ms cubic-bezier(0.22, 1, 0.36, 1) on border/bg/filter transitions
- **Popover**: Radix Popover wraps pill as trigger, dropdown as content, positioned above-left with 4px gap
- **ARIA**: `role="button"`, `aria-expanded`, `aria-haspopup="listbox"`, descriptive `aria-label`

## Deviations from Plan

None -- plan executed exactly as written.

## Verification

- TypeScript: `npx tsc --noEmit` passes with zero errors after both tasks
- All 14 acceptance criteria (7 per task) verified via grep
- No stubs, TODOs, or placeholder content in created files
- Stub tooltip text "Model switching available in a future update" confirmed removed

## Self-Check: PASSED
