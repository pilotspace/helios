# Phase 10: Agent Surface - Context

**Gathered:** 2026-04-26
**Status:** Ready for planning
**Mode:** Auto-generated (autonomous)

<domain>
## Phase Boundary

Build the agent experience surface: permission modes, plan approval workflow, subagent pills, todo panel, per-turn checkpoints, rewind menu, persistent kill switch, cost ticker, spend cap with graceful downgrade, and phase-grouped tool-call rendering. The goal is agent work that feels confident and controllable — progressive disclosure of Plan→Act→Verify→Reflect phases with approval gates that never surprise the user.

This phase makes the agent loop visible. Prior phases built the streaming pipeline (Phase 3), session management (Phase 4), and artifact tools (Phase 6). Phase 10 adds the control surface on top: users see what the agent is doing, can approve or reject plans, track costs, rewind to any checkpoint, and always have a kill switch.

</domain>

<decisions>
## Implementation Decisions

### Permission Modes (AGT-01)
- Shift+Tab cycles three modes: Normal → Plan → Accept-edits
- Persistent status pill at bottom-right of composer (8px margin)
- State stored in session-store, persists per session
- Normal: agent acts freely within DEFAULT permission tier
- Plan: agent must produce a plan artifact before acting
- Accept-edits: agent auto-executes approved categories, prompts for others

### Plan Mode & Approval (AGT-02)
- Agent produces editable Markdown plan artifact (reuses Phase 8 artifact editing)
- 4-option approval dialog: (1) Yes, auto-accept edits (2) Yes, manually approve each (3) No, refine the plan (4) Tell agent what to change
- Approval dialog renders as inline Card below the plan artifact
- Plan artifacts are regular artifacts with `kind: "markdown"` and `created_by: Agent`

### Subagent Pills (AGT-04, AGT-05)
- Task tool spawns render as colored pills inline in the chat transcript
- Collapsed: single-line with agent name + status icon (spinner/check/error)
- Pill colors: 4 rotating hues from design token palette
- Click expands to overlay showing prompt + output
- Maps to Claude Code's `task-notification` pattern

### Todo Panel (AGT-06)
- Right-rail panel (reuses Phase 2 gutter/pane pattern)
- Tasks driven by Plan→Act→Verify→Reflect phase events
- States: pending (gray), in-progress (accent pulse), complete (green check), failed (red)
- Each task expandable to show tool-call trace
- Collapses when no agent work is active

### Checkpoints & Rewind (AGT-07, AGT-08)
- Per-turn checkpoints created automatically on every assistant turn
- Stored as in-memory snapshots (real Lunaris Episodes deferred to future milestone)
- Cmd+Shift+Z opens 4-option rewind menu:
  1. Restore conversation (messages only)
  2. Restore artifacts (artifact versions)
  3. Restore both
  4. Summarize from here (collapse turns into summary)
- Rewind truncates conversation at checkpoint, preserving branching from Phase 4

### Kill Switch (AGT-10)
- Persistent red button in header, always visible when agent is running
- Click triggers CancellationToken::cancel() (Phase 3 wiring)
- Sends synthetic `ToolResult::Error("Interrupted")` for all in-flight tools
- 44px minimum touch target (accessibility)
- Visual: red square-stop icon, pulsing border while tools are in-flight

### Permission Cascade (AGT-11)
- 3 UI tiers: AUTO (no UI, read-only tools), DEFAULT (inline approval card), CRITICAL (blocking modal with 5-min auto-reject)
- Maps to helios-engine policy five-layer cascade
- Studio v1: simplified in-memory permission rules (no engine policy integration yet)
- Inline approval card: tool name, description, approve/deny buttons, auto-approve toggle
- Critical modal: centered Dialog with countdown timer, destructive action highlighting

### Cost Ticker (AGT-12)
- Live counter in header: `Xm Ys · $Z.ZZ · N steps`
- Driven by `AgentEvent::TokenUsed { usage, model, phase }` (new StudioEvent variant)
- Context window percentage for amber (>70%) / red (>90%) threshold states
- Updates on each token usage event, persists per session
- Geist Mono font for numbers

### Spend Cap (AGT-13)
- Settings: configurable hard spend cap per session ($X.XX)
- When cap reached: graceful fallback to cheaper model (TwoTierModel executor downgrade)
- Warning toast at 80% of cap
- Hard stop at 100% with explanation dialog

### Phase-Grouped Tool Rendering (AGT-14, AGT-16)
- Related tools grouped into named phases ("Research · 5 searches", "Implementation · 12 edits")
- Each phase collapsed to single row with tool count
- Expand-all at phase level
- Tool-call errors auto-expand in the transcript (AGT-16)
- Phase names derived from `PhaseStart { phase }` events

### Backend Approach — Mock/Simplified for Studio v1
- Checkpoints: in-memory snapshots (not Lunaris Episodes) — snapshot conversation + artifact state per turn
- Permission cascade: hardcoded rules per tool category, not engine policy integration
- Cost tracking: accumulate from token events, estimate costs from model pricing table
- Spend cap enforcement: check after each tool call, not mid-stream
- Kill switch: reuses Phase 3 CancellationToken wiring

### Claude's Discretion
- Checkpoint snapshot data structure (conversation + artifact version IDs)
- Phase detection heuristic for tool grouping (tool name prefix matching vs explicit phase events)
- Subagent pill color rotation algorithm
- Cost estimation model pricing table values
- Permission rule definitions per tool category
- Todo panel collapse/expand transition timing

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `studio/src-ui/src/hooks/use-event-stream.ts` — event dispatch, add TokenUsed/PhaseStart handlers
- `studio/src-ui/src/stores/session-store.ts` — session state, add permission mode
- `studio/src-ui/src/components/chat/MessageBubble.tsx` — chat transcript, render tool groups and subagent pills
- `studio/src-ui/src/components/layout/Shell.tsx` — header bar for kill switch + cost ticker
- `studio/src-ui/src/components/layout/ArtifactPane.tsx` — pane pattern for todo panel
- `studio/src-ui/src/components/layout/Gutter.tsx` — drag-resize for todo panel
- `studio/src-tauri/src/ipc/session.rs` — CancellationToken for kill switch
- `studio/src-tauri/src/events/mod.rs` — StudioEvent enum for new variants
- `studio/src-ui/src/components/artifact/` — artifact editing for plan artifacts
- `sonner` — toast for spend cap warnings

### Integration Points
- Shell.tsx header → add kill switch button + cost ticker
- MessageBubble.tsx → render SubagentPill, PhaseGroupedTools
- session-store.ts → add permissionMode, checkpoints
- use-event-stream.ts → handle token_used, phase_start, subagent_spawned events
- events/mod.rs → add TokenUsed, SubagentSpawned, CheckpointCreated variants
- Settings panel → add spend cap configuration

</code_context>

<specifics>
## Specific Ideas

- Permission mode pill as a cycle button (Shift+Tab) with 3 states, animated transition
- Plan approval as an inline Card component below the plan artifact in the chat
- Subagent pills as inline-flex elements in the message stream with Radix Popover for expansion
- Todo panel as a right-rail that overlays or shares space with the artifact pane
- Rewind menu as a Radix DropdownMenu anchored to a header button
- Cost ticker uses requestAnimationFrame for smooth updates during streaming
- Phase grouping uses a simple state machine: PhaseStart opens a group, next PhaseStart or stream end closes it

</specifics>

<deferred>
## Deferred Ideas

- Real Lunaris Episode checkpoints (future milestone)
- Engine policy cascade integration (v1.1)
- Agents inbox in sidebar — running/awaiting-you/done (AGT-09, v1.1)
- Chronological ↔ Grouped toggle (AGT-15, v1.1)
- Queue input for next turn during streaming (AGT-17, v1.1)
- Native OS notification on agent completion (AGT-18, v1.1)

</deferred>
