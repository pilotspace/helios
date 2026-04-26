---
phase: 11-mcp-integration
plan: "01"
subsystem: mcp
tags: [mcp, connection-state, state-machine, events, specta, tdd]
dependency_graph:
  requires: []
  provides:
    - "ConnectionState enum with guarded transition_to()"
    - "McpServerStatusPayload (Specta+Serde)"
    - "StudioEvent::McpServerStatusChanged variant"
    - "namespace_deny_match() with boundary-correct logic"
  affects:
    - studio/src-tauri/src/events/mod.rs
    - studio/src-tauri/src/services/mcp/
    - crates/helios-mcp/src/tool.rs
tech_stack:
  added: []
  patterns:
    - "5-state guard matrix via transition_to() → Result<ConnectionState, McpStateError>"
    - "tauri_specta::Event derive on StudioEvent for collect_events![] registration"
    - "boundary-normalised deny-rule matching via trim_end_matches('_') + starts_with"
key_files:
  created:
    - studio/src-tauri/src/services/mcp/mod.rs
    - studio/src-tauri/src/services/mcp/types.rs
  modified:
    - studio/src-tauri/src/services/mod.rs
    - studio/src-tauri/src/events/mod.rs
    - studio/src-tauri/src/lib.rs
    - studio/src-tauri/Cargo.toml
    - crates/helios-mcp/src/tool.rs
    - crates/helios-mcp/src/lib.rs
decisions:
  - "Used snake_case tag 'mcp_server_status_changed' per existing StudioEvent convention (rename_all = snake_case); plan prose said PascalCase but codebase convention wins"
  - "Placed tests inline in #[cfg(test)] mod tests per CLAUDE.md mandate; skipped types_tests.rs separate file mentioned in plan files list"
  - "Added tauri-specta 'derive' feature to enable #[derive(tauri_specta::Event)] on StudioEvent so collect_events![] compiles"
  - "ConnectionState derives Copy + Eq (in addition to plan-required PartialEq) — unit-only enum, no cost, eliminates .clone() noise"
metrics:
  duration: "~25 minutes"
  completed: "2026-04-26"
  tasks_completed: 2
  files_changed: 8
---

# Phase 11 Plan 01: MCP Type Contracts Summary

**One-liner:** ConnectionState 5-state machine with guarded transitions, McpServerStatusChanged StudioEvent variant exported via Specta, and namespace_deny_match() boundary-correct deny matcher for MCP-09.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 (RED) | ConnectionState + McpServerStatusPayload — failing tests | `4900078` | services/mcp/types.rs, services/mcp/mod.rs, services/mod.rs |
| 1 (GREEN) | ConnectionState state machine implementation | `9f57786` | services/mcp/types.rs |
| 2 (RED) | namespace_deny_match stub + McpServerStatusChanged tests | `6c862b7` | crates/helios-mcp/src/tool.rs, events/mod.rs, lib.rs, Cargo.toml |
| 2 (GREEN) | namespace_deny_match implementation + lib.rs export | `a3ea683` | crates/helios-mcp/src/tool.rs, crates/helios-mcp/src/lib.rs |

## TDD Gate Compliance

RED/GREEN sequence confirmed for both tasks:
- Task 1 RED: `4900078` — stub methods (always false/succeeds), 11 tests failing
- Task 1 GREEN: `9f57786` — full guard matrix, all 200 studio tests pass
- Task 2 RED: `6c862b7` — stub namespace_deny_match (always false), 3 tests failing
- Task 2 GREEN: `a3ea683` — boundary-correct implementation, all 30 mcp + 201 studio tests pass

## Test Results

| Suite | Tests | Status |
|-------|-------|--------|
| helios-mcp (tool tests) | 15 | PASS |
| helios-mcp (all including doc tests) | 30 | PASS |
| helios-studio (services::mcp) | 13 | PASS |
| helios-studio (total) | 201 | PASS |
| export_bindings | 1 | PASS |

Total new tests added: 6 deny_match tests (helios-mcp) + 13 ConnectionState/payload tests (helios-studio) + 1 McpServerStatusChanged wire format test = 20 new tests.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Convention] snake_case wire tag instead of PascalCase**
- **Found during:** Task 2
- **Issue:** Plan prose said `McpServerStatusChanged` serializes as `{"type":"McpServerStatusChanged",...}` but `StudioEvent` uses `#[serde(rename_all = "snake_case")]` — actual tag is `"mcp_server_status_changed"`
- **Fix:** Test verifies `"mcp_server_status_changed"` (snake_case); plan prose was wrong, codebase convention wins
- **Files modified:** `studio/src-tauri/src/events/mod.rs`

**2. [Rule 2 - Missing dependency] tauri_specta::Event derive required for collect_events![]**
- **Found during:** Task 2
- **Issue:** `collect_events![events::StudioEvent]` requires `StudioEvent: tauri_specta::Event`, which needs the `derive` feature and `#[derive(tauri_specta::Event)]`
- **Fix:** Added `"derive"` to tauri-specta features in Cargo.toml; added `tauri_specta::Event` to StudioEvent derives
- **Files modified:** `studio/src-tauri/Cargo.toml`, `studio/src-tauri/src/events/mod.rs`

**3. [Rule 1 - Convention] Inline tests instead of types_tests.rs**
- **Found during:** Task 1 (pre-implementation check)
- **Issue:** Plan listed `services/mcp/types_tests.rs` as a file to create, but CLAUDE.md mandates inline `#[cfg(test)] mod tests`
- **Fix:** Tests placed inline in types.rs per CLAUDE.md hard rule
- **Files modified:** N/A (file was simply not created)

**4. [Rule 2 - Enhancement] ConnectionState derives Copy + Eq**
- **Found during:** Task 1
- **Issue:** Plan only mandated PartialEq; Copy + Eq are free on unit-only enums and eliminate .clone() noise in match arms
- **Fix:** Added Copy + Eq to ConnectionState derives
- **Files modified:** `studio/src-tauri/src/services/mcp/types.rs`

### Out-of-scope Pre-existing Issues (Deferred)

Pre-existing `cargo fmt` issues in the following files are NOT caused by this plan's changes and are deferred per deviation scope boundary rule:
- `studio/src-tauri/src/app_state.rs`
- `studio/src-tauri/src/ipc/agent.rs`
- `studio/src-tauri/src/ipc/memory.rs`

## Verification Results

```
cargo test -p helios-mcp -- tool                          ✓ 15 passed
cargo test -p helios-studio -- services::mcp              ✓ 13 passed
cargo test -p helios-studio -- export_bindings            ✓ 1 passed
cargo clippy -p helios-studio -p helios-mcp -- -D warnings ✓ No issues
cargo fmt --check -p helios-mcp                           ✓ Clean
```

## Known Stubs

None — all ConnectionState guard methods and namespace_deny_match() are fully implemented.

## Threat Flags

No new security-relevant surface beyond what the plan's threat model covers.
- T-11-01-1 (Tampering/namespace_deny_match): Mitigated — boundary `__` check enforced, substring collision impossible
- T-11-01-2 (Elevation/ConnectionState transitions): Mitigated — transition_to() returns Result, rejects invalid moves
- T-11-01-3 (Information/McpServerStatusPayload): Accepted — payload contains only server name + state + optional non-secret error string

## Self-Check: PASSED
