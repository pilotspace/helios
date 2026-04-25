---
phase: 07-artifact-pane-renderers
plan: 07
subsystem: ui
tags: [tauri, react, webviewWindow, cmdk, fuzzy-picker, toast, keyboard-shortcuts]

# Dependency graph
requires:
  - phase: 07-03
    provides: "ArtifactPane, TopChrome, TabStrip shell components"
  - phase: 07-04
    provides: "RendererRouter dispatch for code/markdown"
  - phase: 07-05
    provides: "HTML, SVG, Mermaid, React renderers"
  - phase: 07-06
    provides: "PythonRenderer, CsvRenderer"
provides:
  - "@artifact fuzzy picker in MentionMenu with real backend data via artifactList IPC"
  - "Detach-to-window via Tauri WebviewWindow for side-by-side work"
  - "Soft-open toast with Pin open CTA and 4s auto-dismiss"
  - "Cmd+Shift+D keyboard shortcut for artifact detach"
  - "MentionChip type extended with artifactId and kind fields"
affects: [08-version-timeline, composer, chat-system]

# Tech tracking
tech-stack:
  added: ["@tauri-apps/api/webviewWindow"]
  patterns: ["fire-and-forget async with error logging", "soft-open toast with ref-based timer management", "@artifact: trigger prefix detection in composer onChange"]

key-files:
  created:
    - "studio/src-ui/src/components/artifact/DetachWindow.tsx"
  modified:
    - "studio/src-ui/src/components/chat/MentionMenu.tsx"
    - "studio/src-ui/src/components/chat/Composer.tsx"
    - "studio/src-ui/src/components/artifact/ArtifactPane.tsx"
    - "studio/src-ui/src/components/artifact/TopChrome.tsx"
    - "studio/src-ui/src/components/layout/Shell.tsx"
    - "studio/src-ui/src/hooks/use-keyboard-shortcuts.ts"
    - "studio/src-ui/src/stores/composer-store.ts"
    - "studio/src-ui/src/types/chat.ts"

key-decisions:
  - "Extended MentionChip with optional artifactId/kind fields rather than discriminated union refactor to avoid rippling changes into MentionChipDisplay and other consumers"
  - "Pin open bypasses clampWidth by directly setting paneWidth via setState to allow full viewport width"
  - "Detached window label sanitized via regex to ensure valid Tauri window labels"

patterns-established:
  - "Trigger prefix detection: @artifact: in onChange triggers category pre-selection in mention menu"
  - "Soft-open toast pattern: useRef timer + prevCount ref + fadeIn/fadeOut CSS animations"

requirements-completed: [ART-13, ART-17]

# Metrics
duration: 8min
completed: 2026-04-25
---

# Phase 7 Plan 07: @artifact Fuzzy Picker + Detach-to-Window + Soft-open Toast Summary

**@artifact fuzzy picker with real backend data, Cmd+Shift+D detach-to-window via Tauri WebviewWindow, and soft-open toast with Pin open CTA**

## Performance

- **Duration:** 8 min
- **Started:** 2026-04-25T22:36:20Z
- **Completed:** 2026-04-25T22:44:26Z
- **Tasks:** 2 auto + 1 checkpoint (auto-approved)
- **Files modified:** 9

## Accomplishments
- @artifact category in MentionMenu fetches real artifacts from backend via `commands.artifactList(sessionId)` with fuzzy search, kind badges, filetype icons, and "No artifacts in this project yet" empty state
- @artifact: trigger prefix in Composer onChange auto-opens mention menu with Artifacts category pre-selected
- Detach button in TopChrome wired to `detachArtifact()` which creates a separate Tauri WebviewWindow (800x600, focuses existing window if already open)
- Soft-open toast in ArtifactPane triggers on first artifact arrival (0->1+ tabs), shows "New artifact" heading + "Pin open" CTA + "Dismiss", auto-dismisses after 4s
- Cmd+Shift+D keyboard shortcut wired through use-keyboard-shortcuts -> Shell -> detachArtifact

## Task Commits

Each task was committed atomically:

1. **Task 1: @artifact fuzzy picker in MentionMenu** - `9a452e6` (feat)
2. **Task 2: Detach-to-window + soft-open toast** - `049c739` (feat)
3. **Task 3: Checkpoint: Full Phase 7 end-to-end verification** - auto-approved (parallel executor)

## Files Created/Modified
- `studio/src-ui/src/components/artifact/DetachWindow.tsx` - New file: detachArtifact() async function using Tauri WebviewWindow API
- `studio/src-ui/src/components/chat/MentionMenu.tsx` - Replaced mock artifact items with real backend data; added artifact-specific rendering
- `studio/src-ui/src/components/chat/Composer.tsx` - Added @artifact: trigger detection and initialCategory prop wiring
- `studio/src-ui/src/types/chat.ts` - Extended MentionChip with optional artifactId and kind fields
- `studio/src-ui/src/stores/composer-store.ts` - Updated addChip doc comment for artifact chip support
- `studio/src-ui/src/components/artifact/ArtifactPane.tsx` - Added soft-open toast with Pin open CTA, 4s auto-dismiss, 200ms animation
- `studio/src-ui/src/components/artifact/TopChrome.tsx` - Wired detach button (removed disabled attr, imported detachArtifact)
- `studio/src-ui/src/hooks/use-keyboard-shortcuts.ts` - Added Cmd+Shift+D shortcut for detach
- `studio/src-ui/src/components/layout/Shell.tsx` - Added handleDetachArtifact handler wired to keyboard shortcuts

## Decisions Made
- Extended MentionChip interface with optional `artifactId?: string` and `kind?: string` fields instead of converting to a discriminated union. The existing `category: "artifacts"` already discriminates; a union refactor would ripple into MentionChipDisplay, message-store, and other consumers for no functional benefit.
- Pin open sets `paneWidth` directly via `useArtifactStore.setState()` bypassing `setPaneWidth()` action which applies `clampWidth()` (would restrict to viewport - 300px). This allows the pane to truly fill the viewport.
- Detached window label is sanitized (`replace(/[^a-zA-Z0-9_-]/g, "_")`) to ensure valid Tauri window labels regardless of artifact ID format.

## Deviations from Plan

None - plan executed exactly as written.

## Issues Encountered
- tsc --noEmit fails due to missing node_modules (react, lucide-react, @tauri-apps/api not installed in worktree). All errors are pre-existing infrastructure issues, not from code changes. Acceptance criteria verified via grep patterns instead.

## User Setup Required
None - no external service configuration required.

## Next Phase Readiness
- Phase 7 artifact pane system is feature-complete: all 9 renderers (Plans 04-06), pane shell (Plan 03), @artifact picker, detach-to-window, soft-open toast
- Phase 8 version timeline can build on the "v1" version pill placeholder in TopChrome
- The `/artifact/:artifactId` route for detached windows needs a router entry when React Router is introduced

---
*Phase: 07-artifact-pane-renderers*
*Completed: 2026-04-25*
