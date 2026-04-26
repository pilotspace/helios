# 08-07 Summary: Export Menu + Error Recovery

**Status:** Complete
**Commits:** 62664b3, c8bb4cb, 76423b3, 41e43ea, eca7582

## What was built

### Export
- `ExportMenu` component — dropdown with Download, Copy to clipboard, Save to project directory
- `useExport` hook — handles native save dialog (tauri-plugin-dialog), clipboard API, file write (tauri-plugin-fs)
- Integrated into TopChrome action cluster

### Error Recovery
- Enhanced `ErrorBanner` — inline red-border banner with stack trace on runtime error in preview
- "Fix with Helios" button — prefills composer with error context for agent to debug
- `RevertConfirmCard` — "Revert to last working version" with confirmation dialog
- Revert rolls back to previous MVCC version via artifact-store

### Deviation
- Added `versionId` passthrough in RendererRouter to enable revert-to-version from any renderer

## TDD

- RED: 4 failing tests for useExport hook (download, copy, save, error states)
- GREEN: All tests pass after implementation (131 total in plan scope)

## Files created/modified

- `studio/src-ui/src/components/artifact/ExportMenu.tsx` (new)
- `studio/src-ui/src/components/artifact/RevertConfirmCard.tsx` (new)
- `studio/src-ui/src/hooks/use-export.ts` (new)
- `studio/src-ui/src/hooks/use-error-recovery.ts` (new)
- `studio/src-ui/src/hooks/__tests__/use-export.test.ts` (new)
- `studio/src-ui/src/components/artifact/renderers/ErrorBanner.tsx` (modified — added composer prefill + revert)
- `studio/src-ui/src/components/artifact/renderers/RendererRouter.tsx` (modified — versionId passthrough)
- `studio/src-ui/src/components/artifact/TopChrome.tsx` (modified — added ExportMenu)
