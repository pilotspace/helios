---
phase: 05-model-providers-byok
plan: 06
subsystem: studio-ui
tags: [settings, byok, provider-management, key-validation, ipc, ui-components]
dependency_graph:
  requires:
    - phase: 05-01
      provides: "ModelInfo, ProviderConfig, useModelStore types and store"
    - phase: 05-04
      provides: "IPC commands: addProvider, removeProvider, validateProvider, listProviders"
  provides:
    - "useProviderSettings hook wrapping provider IPC with loading/validation state"
    - "KeyValidationChip component for pending/success/failure validation display"
    - "ProviderRow component for cloud API key and local endpoint configuration"
    - "ModelProviders settings section with cloud/local grouping and empty state"
    - "SettingsOverlay temporary dialog accessible via gear icon in sidebar"
  affects: [studio/src-ui/src/components/layout/Shell.tsx, studio/src-ui/src/components/layout/Sidebar.tsx, studio/src-ui/src/components/sidebar/SidebarHeader.tsx]
tech_stack:
  added: []
  patterns: [ipc-hook-pattern, validation-state-machine, expandable-row, settings-overlay]
key_files:
  created:
    - studio/src-ui/src/hooks/use-provider-settings.ts
    - studio/src-ui/src/components/settings/KeyValidationChip.tsx
    - studio/src-ui/src/components/settings/ProviderRow.tsx
    - studio/src-ui/src/components/settings/ModelProviders.tsx
    - studio/src-ui/src/components/settings/SettingsOverlay.tsx
    - studio/src-ui/src/components/settings/index.ts
  modified:
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/components/layout/Sidebar.tsx
    - studio/src-ui/src/components/sidebar/SidebarHeader.tsx
    - studio/src-ui/src/ipc/bindings.ts
decisions:
  - "Used useModelStore directly instead of useModelPicker (Plan 05 parallel, not available on this branch) -- Rule 3 deviation"
  - "Provider icons rendered as first-letter circle placeholders (20px) -- brand SVGs deferred to Phase 12 design polish"
  - "SettingsOverlay uses shadcn Dialog as temporary container -- Phase 12 (SET-03) replaces with full settings panel"
  - "Regenerated bindings.ts via specta to include Phase 5 model IPC commands"
  - "Empty state emoji key icon (U+1F511) used as lightweight placeholder -- Phase 12 will provide branded illustration"
metrics:
  duration: 483s
  completed: 2026-04-25T16:53:59Z
  tasks: 2
  files: 10
---

# Phase 05 Plan 06: Settings Model Providers Panel Summary

Settings panel for BYOK provider configuration with expandable provider rows, password-masked key input with eye toggle, validation chip states, and local endpoint URL management, accessible via gear icon in sidebar header.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | use-provider-settings hook + KeyValidationChip + ProviderRow | a328258 | hooks/use-provider-settings.ts, settings/KeyValidationChip.tsx, settings/ProviderRow.tsx, settings/index.ts, ipc/bindings.ts |
| 2 | ModelProviders settings section + Shell integration | 120d3ff | settings/ModelProviders.tsx, settings/SettingsOverlay.tsx, settings/index.ts, layout/Shell.tsx, layout/Sidebar.tsx, sidebar/SidebarHeader.tsx |
| 3 | Visual checkpoint (auto-approved) | -- | -- |

## What Was Built

### use-provider-settings.ts (220 lines)
- `useProviderSettings()` hook wrapping IPC commands: `addKey`, `removeKey`, `validateKey`, `setEndpoint`
- Per-provider `Map<string, boolean>` loading state and `Map<string, ValidationState>` validation state machine
- `ValidationState` discriminated union: idle | pending | success (with models) | failure (with error)
- Auto-refreshes model store via `listProviders` -> `setProviders` after mutations
- Maps `ProviderEntry` (IPC snake_case) -> `ProviderConfig` (frontend camelCase) for store sync

### KeyValidationChip.tsx (85 lines)
- Three states: pending (Loader2 spinner + "Testing..."), success (CheckCircle + "Connected" + model list), failure (XCircle + error)
- UI-SPEC Section 6 compliant: 28px height, 8px radius, 8% alpha semantic color bg, 13px/400 text
- Accessibility: `role="status"` `aria-live="polite"` for screen reader announcements
- 150ms fade-in animation

### ProviderRow.tsx (406 lines)
- Collapsed state: 56px height, provider icon + name, "Add key" (ghost, accent) or status dot + "Remove"
- Expanded state: password input (Geist Mono, 40px height, 8px radius) + eye toggle (Eye/EyeOff Lucide)
- Local variant: additional endpoint URL input with localhost prefills (Ollama :11434, vLLM :8000, LM Studio :1234)
- "Test & save" CTA: accent bg, 36px height, 13px/600 label
- Hint text: "Stored in OS keychain. Never leaves your device."
- Security (T-05-12): type="password" default, autocomplete="off", key cleared after save

### ModelProviders.tsx (194 lines)
- Section heading "Model Providers" (20px/600, -0.01em letter-spacing)
- Empty state: "Add your first API key to start chatting" + body copy
- Cloud providers section (5): Anthropic, OpenAI, Gemini, Azure OpenAI, AWS Bedrock
- Local providers section (3): Ollama, vLLM, LM Studio
- Section labels: uppercase 11px/600 "CLOUD" / "LOCAL"

### SettingsOverlay.tsx (46 lines)
- Temporary Dialog wrapper for Phase 5 (Phase 12 SET-03 replaces)
- 520px max-width, 80vh max-height, panel bg, subtle border
- sr-only DialogTitle for accessibility

### Shell/Sidebar/SidebarHeader integration
- Settings gear icon (Lucide Settings, 18px) added to SidebarHeader action buttons
- `onOpenSettings` prop threaded: Shell -> Sidebar -> SidebarHeader
- `settingsOpen` state and `SettingsOverlay` rendered in Shell

### Bindings regeneration
- Ran `cargo test -p helios-studio export_bindings` to regenerate bindings.ts
- Now includes: `listProviders`, `addProvider`, `removeProvider`, `validateProvider`, `listModels`, `setDefaultModel`
- New types: `ProviderEntry`, `ValidationResult`, `CostTier`, `ModelInfo`, `ProviderKind`, `ProviderStatus`

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] useModelPicker hook not available**
- **Found during:** Task 2
- **Issue:** Plan says "Use useModelPicker() to get providers list" but that hook is from Plan 05 (parallel Wave 3, not on this branch)
- **Fix:** Used useProviderSettings hook's own `providers` state populated via `listProviders` IPC instead of useModelPicker
- **Files modified:** ModelProviders.tsx
- **Commit:** 120d3ff

**2. [Rule 3 - Blocking] IPC bindings.ts stale**
- **Found during:** Task 1 setup
- **Issue:** bindings.ts only had session/chat commands, missing model provider IPC commands
- **Fix:** Regenerated via `cargo test -p helios-studio export_bindings` -- Plan 04's model.rs commands now included
- **Files modified:** studio/src-ui/src/ipc/bindings.ts
- **Commit:** a328258

**3. [Rule 1 - Bug] Implicit any parameters in strict mode**
- **Found during:** Task 1 verification
- **Issue:** tsconfig has `strict: true` + `noUnusedParameters`; arrow function parameters in useState setters and event handlers needed explicit types
- **Fix:** Added explicit type annotations to all callback parameters (Map, boolean, React.MouseEvent, React.KeyboardEvent, React.ChangeEvent)
- **Files modified:** ProviderRow.tsx, use-provider-settings.ts
- **Commit:** a328258

## Threat Mitigations Applied

| Threat ID | Mitigation | Implementation |
|-----------|-----------|----------------|
| T-05-12 (Information Disclosure) | Password masking + reveal toggle + autocomplete off + state clear | ProviderRow: `type="password"` default, Eye/EyeOff toggle on explicit click, `autocomplete="off"`, `setApiKey("")` after save |
| T-05-13 (IPC transport) | Key passes via Tauri invoke, not network | useProviderSettings wraps commands.addProvider/validateProvider (same-process IPC) |
| T-05-14 (Validation spoofing) | Error messages never contain key material | KeyValidationChip displays `state.error` from backend which strips key content |

## Self-Check: PASSED

All 6 created files verified on disk. Both task commits (a328258, 120d3ff) verified in git log.
