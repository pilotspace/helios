---
phase: 05-model-providers-byok
plan: 01
subsystem: studio-ui
tags: [types, zustand, model-selection, tdd, byok]
dependency_graph:
  requires: []
  provides: [ModelInfo, ProviderConfig, CostTier, ModelSelection, useModelStore, selectAutoModel]
  affects: [studio/src-ui/src/types/model.ts, studio/src-ui/src/stores/model-store.ts, studio/src-ui/src/stores/index.ts]
tech_stack:
  added: []
  patterns: [zustand-store, discriminated-union, pure-function-types, tdd-red-green]
key_files:
  created:
    - studio/src-ui/src/types/model.ts
    - studio/src-ui/src/stores/model-store.ts
    - studio/src-ui/src/stores/__tests__/model-store.test.ts
  modified:
    - studio/src-ui/src/stores/index.ts
decisions:
  - "selection vs sessionDefaultModelId: selection is the picker's draft state (auto/explicit); sessionDefaultModelId persists per-session. Both participate in priority chain but serve different roles."
  - "COST_TIERS runtime constant exported alongside CostTier type to enable runtime validation (TS type erasure means types alone cannot be tested)."
  - "Auto-selection defaults to 'general' complexity when no explicit complexity is provided to getEffectiveModel()."
metrics:
  duration: 463s
  completed: 2026-04-25T14:25:12Z
  tasks: 2
  files: 4
---

# Phase 05 Plan 01: Model Types, Store, and Auto-Selection Summary

Zustand model store with auto-selection routing (Sonnet/Haiku/Opus), per-session defaults, per-message overrides, and full type contracts for the BYOK model system.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 (RED) | Failing tests for model types and auto-selection | f1bc21c | stores/__tests__/model-store.test.ts |
| 1 (GREEN) | Implement model type contracts and pure functions | 1dd6f42 | types/model.ts |
| 2 (GREEN) | Zustand model store with session default and overrides | 9efacda | stores/model-store.ts, stores/index.ts |

## What Was Built

### types/model.ts (193 lines)
- **CostTier**: "light" | "medium" | "heavy" with COST_TIERS runtime constant
- **ProviderKind**: "cloud" | "local"
- **ProviderStatus**: "active" | "error" | "disabled" | "unconfigured"
- **TaskComplexity**: "light" | "general" | "heavy" (auto-selection input)
- **ModelInfo**: Full model metadata interface (id, name, descriptor, provider, costTier, contextWindow, vision, tools)
- **ProviderConfig**: Provider with models array, kind, status, optional endpoint
- **ModelSelection**: Discriminated union -- { mode: "auto" } | { mode: "explicit", modelId }
- **AutoSelection**: Result type with taskComplexity + selectedModel
- **costTierGlyph()**: Maps tier to visual glyph (circle variants)
- **costTierLabel()**: Maps tier to accessible label string
- **selectAutoModel()**: Routes light->haiku, general->sonnet, heavy->opus with first-available fallback
- **groupModelsByProvider()**: Groups ModelInfo[] by providerId for dropdown rendering

### stores/model-store.ts (147 lines)
- **useModelStore**: Zustand store following session-store.ts pattern
- **State**: providers, availableModels (flat), selection, sessionDefaultModelId, messageOverrides
- **Actions**: setProviders (rebuilds flat list), setSelection, setSessionDefault, setMessageOverride, clearSessionDefault
- **Derived**: getEffectiveModel (priority: per-message > session default > auto), getDisplayLabel, getGroupedModels, getMessageModel
- **Barrel export**: Added to stores/index.ts

### stores/__tests__/model-store.test.ts (388 lines, 24 tests)
- Tests 1-4: selectAutoModel routing for all complexity tiers + fallback
- Test 5: COST_TIERS runtime values
- Tests 6a-6c: costTierGlyph returns correct glyphs
- Test 7: groupModelsByProvider grouping
- Tests 8a-8b: ModelSelection discriminated union narrowing
- Tests 9-16: Zustand store state management, mutations, priority chain
- Edge cases: empty models, unknown messageId, empty input to grouping

## Decisions Made

1. **selection vs sessionDefaultModelId separation**: `selection` is the current picker draft state (what the user sees in the model pill -- auto or explicit). `sessionDefaultModelId` is a persistent per-session preference that participates in the effective model priority chain. They serve different purposes: selection drives UI display, sessionDefault drives model routing when selection is "auto".

2. **COST_TIERS runtime constant**: TypeScript types are erased at runtime, so `CostTier` alone cannot be tested. Exported `COST_TIERS = ["light", "medium", "heavy"] as const` alongside the type, deriving `CostTier = (typeof COST_TIERS)[number]` for both compile-time safety and runtime testability.

3. **Default auto-selection complexity**: When `getEffectiveModel()` falls through to auto-selection (no per-message override, no session default), it uses "general" complexity, which maps to Sonnet. This is the most common use case per 05-CONTEXT.md.

## TDD Gate Compliance

- RED commit: `f1bc21c` (test(model): add failing tests)
- GREEN commit 1: `1dd6f42` (feat(model): implement type contracts)
- GREEN commit 2: `9efacda` (feat(model): implement Zustand store)

All gates satisfied. 24 tests written before implementation, all fail on RED, all pass on GREEN.

## Deviations from Plan

None -- plan executed exactly as written.

## Known Stubs

None -- all functions are fully implemented with real logic. No placeholder data or TODO markers.

## Verification

- 24/24 vitest tests pass
- 103/103 full test suite passes (no regressions)
- All grep-based acceptance criteria verified for both tasks
- No accidental file deletions
- No untracked files (node_modules is gitignored)

## Self-Check: PASSED

All 4 files found on disk. All 3 commits verified in git log. SUMMARY.md written to .planning.
