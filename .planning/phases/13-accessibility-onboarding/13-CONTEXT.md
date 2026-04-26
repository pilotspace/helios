# Phase 13: Accessibility & Onboarding - Context

**Gathered:** 2026-04-26
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Make all primary flows keyboard-navigable and screen-reader-accessible, ensure state indicators are colorblind-safe, add desktop auto-updater, and build the onboarding experience (time-aware greeting, suggestion chips, first-artifact celebration, BYOK setup within 60 seconds). The final phase before v1.0 ship.

</domain>

<decisions>
## Implementation Decisions

### Keyboard Navigation (SET-08)
- All primary flows: chat, artifacts, sidebar, settings are keyboard-navigable
- Tab order follows visual layout (left sidebar → chat → artifacts/todo)
- Focus trapping in modals (settings, approval dialogs, critical modal)
- Focus indicators: 2px accent outline on :focus-visible
- Skip-to-content link for screen readers

### Screen Reader Labels (SET-08)
- Every interactive element has ARIA labels
- Live regions (aria-live) for streaming content, cost ticker, agent status
- Role attributes on custom components (pills, chips, timeline items)
- Landmark regions: navigation, main, complementary (artifact pane)

### Reduced Motion (SET-08)
- `prefers-reduced-motion` media query respected globally
- All CSS animations have reduced-motion overrides (opacity-only, no transforms)
- Already partially implemented in Phases 9-10 (citation fade, toast slide)
- Phase 13 audits and fills gaps across all components

### Colorblind-Safe Indicators (SET-09)
- Shape encoding redundant with color for all state indicators
- Error: red + triangle icon; Success: green + checkmark; Warning: amber + exclamation
- Connection states: icon shape changes alongside color (circle=connected, X=failed, key=auth)
- Agent phases: distinct icons per phase (search=research, code=implementation, check=verify)

### Auto-Updater (SHL-07)
- `tauri-plugin-updater` with signed `latest.json`
- Update check on launch (silent, non-blocking)
- User-initiated check in Settings → About
- Update notification toast with "Install now" / "Later" options
- Graceful fallback if update server unreachable

### Onboarding (SESS-05)
- Time-aware greeting: "Good morning/afternoon/evening" + user name (if available)
- Four suggestion chips calibrated to artifact strengths:
  1. "Write a React component" (code artifact)
  2. "Draft a project proposal" (markdown artifact)
  3. "Build a data dashboard" (react artifact)
  4. "Analyze this CSV" (csv artifact)
- No forced tour — progressive disclosure only
- First-artifact celebration toast: "Your first artifact! 🎉" (one-time)
- BYOK setup: prominent "Add your API key" card if no providers configured
- Setup flow achievable within 60 seconds of launch

### Claude's Discretion
- ARIA label text for complex components
- Focus order within artifact pane (tab strip → renderer → actions)
- Reduced motion override specifics per component
- Auto-updater check interval (on launch + every 24h?)
- Onboarding chip ordering and copy refinement
- Celebration toast design (animation, duration)

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/styles/globals.css` — prefers-reduced-motion already used in some phases
- `studio/src-ui/src/components/chat/Composer.tsx` — onboarding greeting placement
- `studio/src-ui/src/components/layout/Shell.tsx` — main layout for landmark regions
- `sonner` — toast for celebration and update notification
- `@tauri-apps/plugin-notification` — native notifications for updates

### Integration Points
- All interactive components → add ARIA labels
- All color-coded states → add shape encoding
- Shell.tsx → add landmark regions, skip-to-content
- Composer.tsx → add onboarding greeting and suggestion chips
- Settings → add About section with update check
- globals.css → audit all animations for reduced-motion

</code_context>

<deferred>
## Deferred Ideas

- Voice navigation (v2.0)
- High contrast mode (v1.1)
- Multi-language / i18n (v1.1)
- Guided tour option for power users (v1.1)

</deferred>
