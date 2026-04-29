---
phase: 12-settings-system
plan: 08
status: complete
commits:
  - f946b1b feat(studio): add ExportDialog with format selector and download/copy flows
  - 0ff6809 feat(studio): wire ExportSection into Settings and sidebar context menu
---

# Plan 12-08 Summary: Session Export Dialog (SET-07)

## What was built

### Task 1: ExportDialog + Tests
- **ExportDialog.tsx** (`studio/src-ui/src/components/chat/ExportDialog.tsx`):
  480px Radix Dialog with Markdown/JSON segmented control (radio group),
  Download + Copy to Clipboard + Cancel actions.
  - Download flow: `session_export` IPC -> `save()` (tauri-plugin-dialog) -> `writeTextFile()` (tauri-plugin-fs) -> sonner toast
  - Copy flow: `session_export` IPC -> `navigator.clipboard.writeText()` -> sonner toast
- **5 TDD tests** (`studio/src-ui/src/hooks/__tests__/export.test.tsx`):
  1. `renders format options` — Markdown and JSON visible
  2. `calls session_export on download` — IPC + save + writeTextFile
  3. `copies to clipboard and shows toast` — clipboard API + sonner
  4. `switches format when JSON option is clicked` — aria-checked/data-state
  5. `calls onOpenChange(false) when Escape is pressed` — Radix default

### Task 2: ExportSection + Context Menu Wiring
- **ExportSection.tsx** (`studio/src-ui/src/components/settings/ExportSection.tsx`):
  Settings panel wrapper that opens ExportDialog for the active session.
  Disabled when no session is selected.
- **SettingsPanel.tsx**: Replaced inline ExportSection with imported component.
- **SessionContextMenu.tsx**: Enabled previously-disabled Export stub with
  `onExport` callback prop.
- **SessionRow.tsx**: Added `isExporting` state and `ExportDialog` render,
  wired `onExport` prop to context menu.
- **settings/index.ts**: Added ExportSection barrel export.

## Verification

- 5/5 tests pass (`vitest run src/hooks/__tests__/export.test.tsx`)
- TypeScript compiles with 0 errors (`tsc --noEmit`)

## Threat mitigations

| Threat | Disposition |
|--------|-------------|
| T-12-20 (content disclosure) | accept — user exports own data |
| T-12-21 (malicious markdown) | accept — no re-import path in v1 |
| T-12-22 (preview in settings) | mitigate — preview collapsed by default |
