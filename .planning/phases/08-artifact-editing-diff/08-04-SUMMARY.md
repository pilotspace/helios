# 08-04 Summary: Version Timeline

**Status:** Complete
**Commits:** 761dfe3, e481989, 779c4ac

## What was built

- `useVersionTimeline` hook — derives version list from artifact-store, manages compare selection state
- `VersionTimeline` component — horizontal strip showing up to 5 recent versions as `VersionTab` components
- `VersionTab` — displays version number, created_by (Agent/User icon), timestamp; click to view, active tab has accent border
- `HistoryStrip` — collapsed strip for older versions (>5), click to expand full history
- Wired into `ArtifactPane` layout between TopChrome and renderer area

## TDD

- RED: 6 failing tests for version timeline logic (version ordering, compare selection, history collapse threshold)
- GREEN: All tests pass after implementation
- Tests cover: empty versions, single version, 5+ versions history collapse, compare mode selection, active version switching

## Files created/modified

- `studio/src-ui/src/components/artifact/VersionTimeline.tsx` (new)
- `studio/src-ui/src/components/artifact/VersionTab.tsx` (new)
- `studio/src-ui/src/components/artifact/HistoryStrip.tsx` (new)
- `studio/src-ui/src/hooks/use-version-timeline.ts` (new)
- `studio/src-ui/src/hooks/__tests__/use-version-timeline.test.ts` (new)
- `studio/src-ui/src/components/artifact/ArtifactPane.tsx` (modified — added VersionTimeline)
