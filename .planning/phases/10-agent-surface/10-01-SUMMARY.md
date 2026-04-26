---
phase: 10-agent-surface
plan: 01
subsystem: studio-events
tags: [studio, events, serde, bridge, tdd]
dependency_graph:
  requires: []
  provides: [StudioEvent::SubagentSpawned, StudioEvent::CheckpointCreated, StudioEvent::SpendCapWarning, to_studio_events]
  affects: [studio/src-tauri/src/events/mod.rs, studio/src-tauri/src/events/bridge.rs]
tech_stack:
  added: []
  patterns: [thread-local hue counter, JSON-based subagent name parsing with fallback, character-level truncation for prompt_preview]
key_files:
  created: []
  modified: [studio/src-tauri/src/events/mod.rs, studio/src-tauri/src/events/bridge.rs]
decisions:
  - Changed to_studio_events to return Vec<StudioEvent> alongside existing to_studio_event for multi-event synthesis
  - Subagent name parsed from "subagent_type" then "name" JSON keys with "subagent" fallback
  - Hue index cycles mod 5 (values 0-4) via thread-local Cell counter
  - prompt_preview truncated at character boundary (not byte) to 200 chars
metrics:
  duration: 8m
  completed: 2026-04-26T04:49:44Z
  tasks: 2/2
  files: 2
---

# Phase 10 Plan 01: StudioEvent Extensions for Agent Surface Summary

StudioEvent extended with SubagentSpawned, CheckpointCreated, SpendCapWarning variants; bridge synthesizes SubagentSpawned from Task tool dispatch with 200-char prompt truncation (T-10-01 mitigation)

## Commits

| Task | Type | Hash | Description |
|------|------|------|-------------|
| RED | test | 7bcb150 | Failing bridge tests for Task tool SubagentSpawned synthesis |
| GREEN | feat | 68f1d2e | Add 3 new variants + bridge synthesis + all tests passing |

## What Was Built

### StudioEvent Variants (mod.rs)

Three new variants added to the `StudioEvent` enum (now 21 total):

1. **SubagentSpawned** -- `{ subagent_id, name, prompt_preview, hue_index }` -- emitted when a Task tool is dispatched. Frontend renders as a coloured pill.
2. **CheckpointCreated** -- `{ checkpoint_id, turn_index, message_ids, artifact_version_ids, created_at }` -- emitted after each assistant turn for rewind menu.
3. **SpendCapWarning** -- `{ current_cost_usd, cap_usd, percentage }` -- emitted when session cost approaches the spend cap.

All variants derive `Clone, Debug, Serialize, Deserialize, Type` and serialize with `snake_case` tagged format matching existing wire protocol.

### Bridge Synthesis (bridge.rs)

- **`to_studio_events()`** -- new public function returning `Vec<StudioEvent>`. When a `ToolCall` has `tool_name == "Task"`, produces both `ToolDispatch` and `SubagentSpawned`.
- **`to_studio_event()`** -- existing function preserved unchanged for backward compatibility.
- **Subagent name parsing** -- checks `subagent_type` then `name` JSON keys; falls back to `"subagent"` on any parse failure.
- **Prompt preview truncation** -- capped at 200 characters (T-10-01 threat mitigation).
- **Hue cycling** -- thread-local `Cell<u32>` counter cycling `0..4` (5 slots) for pill colouring.

### Tests (22 passing)

- Master round-trip test updated to cover all 21 variants
- Individual wire format + round-trip tests for SubagentSpawned, CheckpointCreated, SpendCapWarning
- CostUpdate regression guard
- Task tool bridge synthesis (produces 2 events)
- Prompt preview truncation (500-char input truncated to 200)
- Non-Task tool regression guard (produces exactly 1 event)

## Deviations from Plan

None -- plan executed exactly as written.

## TDD Gate Compliance

- RED gate: `test(10-01)` commit at `7bcb150` -- 2 tests fail, 1 passes (regression guard)
- GREEN gate: `feat(10-01)` commit at `68f1d2e` -- all 22 tests pass
- REFACTOR gate: not needed (code is clean after GREEN)

## Threat Surface

| Threat ID | Disposition | Status |
|-----------|-------------|--------|
| T-10-01 (Information Disclosure: prompt_preview) | mitigate | Implemented: truncate_chars() caps at 200 chars in bridge |
| T-10-02 (Tampering: SpendCapWarning.percentage) | accept | Acknowledged: display-only, enforcement in backend |

## Verification

```
cargo test -p helios-studio --lib events -- 22 passed, 127 filtered out
cargo clippy -p helios-studio -- -D warnings: no issues
cargo fmt --check: clean (events files)
```

## Self-Check: PASSED

- [x] studio/src-tauri/src/events/mod.rs -- FOUND (21 variants)
- [x] studio/src-tauri/src/events/bridge.rs -- FOUND (to_studio_events + synthesis)
- [x] Commit 7bcb150 -- FOUND (RED)
- [x] Commit 68f1d2e -- FOUND (GREEN)
