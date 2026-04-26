---
phase: 10-agent-surface
plan: "07"
subsystem: studio-ui
tags:
  - kill-switch
  - cost-ticker
  - context-window-meter
  - agent-surface
  - AGT-10
  - AGT-12
dependency_graph:
  requires:
    - 10-02  # agent-store (agentRunning, cost state, isCapReached)
    - 10-04  # event stream wiring (stopGeneration, useEventStream)
  provides:
    - KillSwitch component (always-visible cancel for running agents)
    - CostTicker component (live cost/time/steps display)
    - ContextWindowMeter component (thin usage bar above content)
    - Shell TodoPanel slot for 10-09
  affects:
    - studio/src-ui/src/components/layout/TitleBar.tsx
    - studio/src-ui/src/components/layout/Shell.tsx
tech_stack:
  added: []
  patterns:
    - Zustand selector subscriptions in leaf components (no prop drilling)
    - Conditional rendering via store state (agentRunning, cost.costUsd)
    - aria-live="polite" 10s ARIA update interval for cost ticker
    - T-10-14 DoS mitigation: isStopping local state disables button after click
key_files:
  created:
    - studio/src-ui/src/components/agent/KillSwitch.tsx
    - studio/src-ui/src/components/agent/CostTicker.tsx
    - studio/src-ui/src/components/agent/ContextWindowMeter.tsx
  modified:
    - studio/src-ui/src/components/layout/TitleBar.tsx
    - studio/src-ui/src/components/layout/Shell.tsx
decisions:
  - KillSwitch uses local isStopping state to disable button after first click (T-10-14); agentRunning→false transition fires post-cancellation toast
  - CostTicker aria-live updates every 10s via setInterval, not on every elapsedSeconds tick, to avoid screen reader spam
  - ContextWindowMeter uses motion-safe:animate-pulse so reduced-motion users never see the pulsing animation
  - TodoPanel slot is a comment between ChatPane and Gutter/ArtifactPane — Plan 10-09 inserts its component there without layout conflict
metrics:
  duration: "~18 minutes"
  completed: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_created: 3
  files_modified: 2
---

# Phase 10 Plan 07: Kill Switch, Cost Ticker, Context Window Meter — Summary

**One-liner:** KillSwitch (always-visible cancel button), CostTicker (Xm Ys · $Z.ZZ · N steps in Geist Mono with amber/red thresholds), and ContextWindowMeter (4px usage bar) wired into Shell header via TitleBar, with TodoPanel slot pre-provisioned for Plan 10-09.

---

## Tasks Completed

| Task | Name | Commit | Key Files |
|------|------|--------|-----------|
| 1 | Create KillSwitch, CostTicker, ContextWindowMeter | b3c71ea | `components/agent/KillSwitch.tsx`, `CostTicker.tsx`, `ContextWindowMeter.tsx` |
| 2 | Integrate into Shell layout with TodoPanel slot | 9ceb8cb | `layout/TitleBar.tsx`, `layout/Shell.tsx` |

---

## What Was Built

### KillSwitch (`components/agent/KillSwitch.tsx`)

- Renders only when `useAgentStore.agentRunning === true` — never behind a menu (AGT-10 hard requirement)
- Destructive secondary button: `border-[#D96565] text-[#D96565] bg-transparent`
- Lucide `StopCircle` (16px) left of "Stop agent" label
- `min-h-[44px] min-w-[100px]` touch target (UI-SPEC §5 accessibility exception)
- Single click: sets `isStopping = true`, calls `stopGeneration()` — T-10-14 DoS mitigation (no duplicate cancels)
- Post-click state: `Loader2` spinning + "Stopping…" text, `disabled`, `opacity-60 cursor-not-allowed`
- When `agentRunning` transitions false after stopping: fires `toast("Agent stopped. In-flight tools were interrupted.", { duration: 3000 })`
- `aria-label="Stop running agent"`, `tabIndex={0}` for keyboard access

### CostTicker (`components/agent/CostTicker.tsx`)

- Visible when `agentRunning || cost.costUsd > 0`
- Format: `Xm Ys · $Z.ZZ · N steps` — middle dot U+00B7, single space each side
- `font-mono text-[11px] font-normal` — Geist Mono 11px weight 400 per UI-SPEC §6
- Threshold colors via `contextWindowPercent`:
  - 0–59%: `var(--color-fg-secondary)` idle
  - 60–79%: `#E0B050` warning amber
  - 80–94%: `#E0B050` pulsing (`animate-pulse`)
  - 95–100%: `#D96565` error red pulsing
- Spend cap reached: appends ` · Cap reached` in `#D96565` (via `isCapReached()`)
- `aria-live="polite"`, accessible label updated every 10s via `setInterval` (avoids screen reader spam)

### ContextWindowMeter (`components/agent/ContextWindowMeter.tsx`)

- Hidden at `contextWindowPercent < 60` (returns null)
- `h-[4px]` full-width bar above content area (`shrink-0` prevents flex collapse)
- Fill: proportional width `${pct}%` from left
- Colors: amber `#E0B050` at 60%+, red `#D96565` at 95%+
- Pulsing at 80%+: `motion-safe:animate-pulse` (SET-08 reduced-motion safe)
- `role="progressbar"` with `aria-valuemin`, `aria-valuemax`, `aria-valuenow`, `aria-label="Context window: X% full"`

### TitleBar integration

Right side container `flex items-center gap-2 pr-2 shrink-0` renders:
1. `<CostTicker />` — self-visible when running or cost accumulated
2. `<KillSwitch />` — self-visible only when agentRunning

### Shell.tsx integration

- `ContextWindowMeter` imported and rendered as full-width sibling below `<TitleBar />` and above the `flex flex-1 min-h-0` content row
- Comment `{/* Phase 10-09: TodoPanel renders here when agent is running */}` placed between `<ChatPane />` and the `{paneVisible && ...}` artifact block — exact insertion point for Plan 10-09

---

## Deviations from Plan

None — plan executed exactly as written.

---

## Threat Model Coverage

| Threat ID | Mitigation Applied |
|-----------|-------------------|
| T-10-14 (DoS: rapid kill switch clicks) | `isStopping` local state disables button immediately after first click, preventing duplicate `stopSession()` IPC calls |
| T-10-15 (Info disclosure: cost display) | Accepted — user's own cost data, no privacy boundary |

---

## Known Stubs

None — all components are fully wired to live store state:
- `KillSwitch` reads `agentRunning` from `useAgentStore`, calls `stopGeneration()` from `useEventStream`
- `CostTicker` reads `cost`, `agentRunning`, `isCapReached()` from `useAgentStore`
- `ContextWindowMeter` reads `cost.contextWindowPercent` from `useAgentStore`

---

## Self-Check: PASSED

Created files confirmed present:
- `studio/src-ui/src/components/agent/KillSwitch.tsx` ✓
- `studio/src-ui/src/components/agent/CostTicker.tsx` ✓
- `studio/src-ui/src/components/agent/ContextWindowMeter.tsx` ✓
- `studio/src-ui/src/components/layout/TitleBar.tsx` (modified) ✓
- `studio/src-ui/src/components/layout/Shell.tsx` (modified) ✓

Commits confirmed:
- `b3c71ea` — feat(tui): add KillSwitch, CostTicker, and ContextWindowMeter components ✓
- `9ceb8cb` — feat(tui): integrate kill switch, cost ticker, and context meter into Shell layout ✓
