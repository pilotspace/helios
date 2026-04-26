# Phase 12: Settings & System - Context

**Gathered:** 2026-04-26
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Build the command palette, keyboard shortcut overlay, unified settings panel, dark/light themes, project management, session export, and desktop system tray. This phase consolidates all prior per-phase settings (model, memory, MCP, spend cap) into a single searchable settings surface and adds system-level features.

</domain>

<decisions>
## Implementation Decisions

### Command Palette (SET-01)
- Cmd+K opens cmdk-based palette
- Scoped sections: Navigate, Actions, Recent Chats, Settings, Help
- Fuzzy search across all sections
- Recent items pinned at top
- cmdk already in package.json deps (used for @mention in Phase 3)

### Keyboard Shortcut Overlay (SET-02)
- "?" key shows overlay with all shortcuts (Linear pattern)
- Grouped by context: Global, Chat, Artifacts, Agent, Settings
- Modal overlay, Escape to dismiss
- Auto-generated from shortcut registry

### Settings Panel (SET-03)
- Left-nav modal layout with search (Linear pattern)
- Consolidates: Models (Phase 5), Memory (Phase 9), MCP (Phase 11), Agent (Phase 10), Display, Projects
- Search filters both nav items and individual settings
- Each section rendered as a scrollable panel

### Themes (SET-04)
- Dark (warm-dark default): #0F0E0D bg, #E8833A accent
- Light: #FAF8F4 bg, #C06020 accent
- System-default detection via `prefers-color-scheme` media query
- next-themes already in deps — use for theme switching
- All color tokens defined as CSS custom properties with light/dark values

### Project Management (SET-06)
- Projects as folders with shared instructions + knowledge
- Create/rename/archive/delete operations
- Project settings stored per-project (memory scope, MCP servers, model preferences)
- Project picker in sidebar or settings

### Session Export (SET-07)
- Export as Markdown or JSON
- Markdown: conversation formatted with headers, code blocks, artifact references
- JSON: raw message array with metadata
- Uses tauri-plugin-dialog for save location, tauri-plugin-fs for write

### System Tray (SHL-06)
- Desktop tray icon shows agent status: running (accent), idle (gray), error (red)
- Tray menu: Show/Hide window, New Chat, Stop Agent, Quit
- Uses tauri system tray API

### Claude's Discretion
- Settings panel section ordering
- Command palette action list (beyond Navigate/Actions/Recent/Settings/Help)
- Project storage format (JSON config per project directory)
- Theme transition animation timing
- Tray icon design (simple circle vs custom icon)

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `cmdk` — already in deps, used for MentionMenu
- `next-themes` — already in deps
- `@tauri-apps/plugin-dialog` — already in deps for export
- `@tauri-apps/plugin-fs` — already in deps for file write
- `studio/src-ui/src/components/settings/SettingsOverlay.tsx` — existing settings shell (Models + Memory + Agent tabs)
- `studio/src-ui/src/hooks/use-keyboard-shortcuts.ts` — existing shortcut hook
- `studio/src-ui/src/styles/tokens.css` — design tokens

### Integration Points
- Shell.tsx → command palette trigger, theme provider
- SettingsOverlay.tsx → expand with all settings sections
- use-keyboard-shortcuts.ts → register Cmd+K and ? shortcuts
- TitleBar.tsx → system tray status indicator

</code_context>

<deferred>
## Deferred Ideas

- Font size slider normal/cozy/comfortable (SET-05, v1.1)
- Global shortcut Cmd+Shift+Space for quick-capture HUD (SHL-06 variant, v1.1)
- File associations for .helios files and helios:// deep links (SHL-08, v1.1)

</deferred>
