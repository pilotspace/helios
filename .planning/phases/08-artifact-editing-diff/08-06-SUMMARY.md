# 08-06 Summary: Element Picker + Surgical Regeneration

**Status:** Complete
**Commits:** 07c0748, 83a540e, dc91123, 4e9151b, d0f365f

## What was built

### Element Picker
- `useElementPicker` hook — manages picker state (active/inactive), listens for postMessage from sandboxed iframe
- `ElementPickerOverlay` — crosshair cursor overlay on HTML/React preview iframes
- postMessage protocol: parent sends `helios:highlight-enable`, iframe sends `helios:element-selected` with element id/tag/classes
- Selection inserts `@element#id` chip into composer via cross-store access to composer-store
- Only available in Preview mode (not Code mode), toggle in TopChrome

### Surgical Regeneration
- `useSurgicalRegeneration` hook — captures Monaco text selection, sends selected lines + surrounding context
- `CodeSelectionContextMenu` — right-click context menu on Monaco selection → "Ask Helios to rewrite"
- Result replaces only the selected range (not entire artifact), creates new MVCC version
- Prefills composer with context about the selected code for user to refine prompt

## TDD

- RED: 8 failing tests (4 element picker, 4 surgical regeneration)
- GREEN: All tests pass after implementation

## Files created/modified

- `studio/src-ui/src/components/artifact/ElementPickerOverlay.tsx` (new)
- `studio/src-ui/src/components/artifact/CodeSelectionContextMenu.tsx` (new)
- `studio/src-ui/src/hooks/use-element-picker.ts` (new)
- `studio/src-ui/src/hooks/use-surgical-regeneration.ts` (new)
- `studio/src-ui/src/hooks/__tests__/use-element-picker.test.ts` (new)
- `studio/src-ui/src/hooks/__tests__/use-surgical-regeneration.test.ts` (new)
- `studio/src-ui/src/components/artifact/TopChrome.tsx` (modified — added picker toggle)
