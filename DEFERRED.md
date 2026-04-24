# W1 TUI Redesign — Deferred Upstream Asks

This file tracks design-brief work that requires changes outside the
`helios-tui` / `helios-cli` scope boundary. Each entry lists the
affected upstream crate and the minimum API needed to unlock the
widget.

## 1. Checkpoint scrubber → `helios-memory::MemoryPort::as_of`

The `CheckpointSource` trait in `crates/helios-tui/src/panes/scrubber.rs`
is currently satisfied by an `InMemoryCheckpointSource` stub. Real
session-history navigation needs:

- A `helios-memory` adapter that maps `HlcStamp` → `Checkpoint { label,
  description }`.
- Wiring in `App` so `←` / `→` / `Space` / `0` keys route through
  `MemoryPort::as_of` and redraw the transcript at the selected frame.

Out of scope for W1 (scope boundary pinned `helios-memory` as read-only).

## 2. Sparkline cost source → engine event stream

`SparklineState::push` currently accepts arbitrary `f64` cost samples.
The production wire-up needs `helios-engine` to emit per-turn cost
events that the TUI sink can consume. Today the only cost signal in
`AgentEvent` is the session-end scorecard, which is too coarse. Upstream
ask: add `AgentEvent::CostDelta { usd: f64 }` or equivalent.

## 3. Sun prompt state machine → App wiring

The `SunPrompt` / `SunPromptPane` widgets ship in
`panes/sun_prompt.rs` but are not yet routed through the `App` draw
pipeline. Adding a `sun_prompt: SunPrompt` field to `App` and driving
its state from `AppState` transitions is a follow-up; this W1 landing
locks the widget API surface so that change is purely additive.

## 4. Gutter wiring in input pane

Same pattern as (3): `GutterPane` is the widget, but the input pane
does not yet reserve a left column for it. Because the current
five-pane layout was shipped and we are holding the scope boundary,
the gutter integration is a `render.rs` concern for a subsequent PR.

## 5. Theme threading through every pane

`Theme::default()` is consulted inside widgets that need colors today.
A future pass should thread a single `Theme` instance from `TuiConfig`
through `App` so `--contrast high` / `--colorblind` propagate uniformly.
The new widgets (`Gutter`, `SunPrompt`, `Sparkline`, `Scrubber`) accept
an explicit `Theme` argument; the legacy widgets read `Theme::default()`
which resolves off process env.

## 6. Scrubber keybindings

The brief calls for `←` / `→` / `Space` / `0` keys bound to the
scrubber. The state-machine methods (`step_back`, `step_forward`,
`toggle_play`, `jump_now`) exist; the keymap entries are deferred to
the same follow-up that adds the `sun_prompt` field to `App`.
