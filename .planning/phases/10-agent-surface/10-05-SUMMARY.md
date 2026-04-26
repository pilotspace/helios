---
phase: 10-agent-surface
plan: 05
subsystem: studio-ipc
tags: [ipc, agent-services, permissions, checkpoints, cost-tracking, plan-mode]
dependency_graph:
  requires: [10-03]
  provides: [agent-ipc-commands, plan-mode-injection]
  affects: [10-06, 10-07, 10-08]
tech_stack:
  added: []
  patterns: [arc-agent-services, std-rwlock-read-clone-drop, pure-helper-extraction]
key_files:
  created:
    - studio/src-tauri/src/ipc/agent.rs
  modified:
    - studio/src-tauri/src/app_state.rs
    - studio/src-tauri/src/ipc/mod.rs
    - studio/src-tauri/src/ipc/session.rs
    - studio/src-tauri/src/lib.rs
decisions:
  - Used bare Result<T, String> instead of IpcResponse<T> (matches codebase convention)
  - AgentServices wrapped in Arc (not Arc<RwLock>) since inner services have their own locks
  - SpendCapEnforcer initialized with cap=0.0 (disabled by default)
  - Extracted build_mode_system_instruction() as pure helper for testability
  - ApprovalRouter queue resolution is a known stub (no engine channel yet)
metrics:
  duration: 7m 45s
  completed: 2026-04-26T05:12:34Z
  tasks: 3/3
  files: 5
---

# Phase 10 Plan 05: Agent IPC Commands Summary

IPC command handlers for Phase 10 agent control surface -- 6 Tauri commands wired through AgentServices into AppState, with Plan mode instruction injection in send_message.

## Tasks Completed

### Task 1: Create AgentServices struct and wire into AppState
- **Commit:** `4f32969`
- **Files:** `studio/src-tauri/src/app_state.rs`
- Added `AgentServices` struct bundling CheckpointService, PermissionCascade, CostTracker, SpendCapEnforcer, and permission_mode (std::sync::RwLock<String>)
- Wired `agent_services: Arc<AgentServices>` into AppState with initialization in `AppState::new()`
- Added test for default permission_mode value ("normal")

### Task 2: Create IPC command handlers in agent.rs
- **Commit:** `56b69ed`
- **Files:** `studio/src-tauri/src/ipc/agent.rs`, `studio/src-tauri/src/ipc/mod.rs`, `studio/src-tauri/src/lib.rs`
- Created 6 Tauri IPC commands:
  - `submit_approval` (AGT-11): Resolves approval with permission side-effects; tool_name parameter (B-1 fix); rejects always-allow on Critical tools (T-10-05)
  - `list_checkpoints` (AGT-07): Returns Vec<CheckpointSnapshot> sorted by turn_index
  - `rewind_to_checkpoint` (AGT-08): Truncates to checkpoint; returns error for invalid ID (T-10-12)
  - `set_spend_cap` (AGT-13): Configures cap + optional fallback model
  - `set_permission_mode` (AGT-01): Validates mode string, writes to std::sync::RwLock
  - `get_agent_cost` (AGT-12): Returns CostSummary via CostTracker::summary() (W-3 fix)
- Registered all 6 commands in specta_builder collect_commands![]
- Added module declaration `pub mod agent` in ipc/mod.rs

### Task 3: Wire Plan mode instruction injection into send_message (AGT-02)
- **Commit:** `6d65a8b`
- **Files:** `studio/src-tauri/src/ipc/session.rs`
- Extracted `build_mode_system_instruction()` as pure testable helper
- send_message reads permission_mode from AgentServices (read-clone-drop pattern, no await under lock)
- Plan mode injects system instruction requiring ArtifactCreate before action
- Accept-edits mode injects lighter "describe before executing" instruction
- Normal mode leaves system instruction empty (existing behavior preserved)
- 4 unit tests: plan injection, accept-edits, normal, unknown mode fallback

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Used Result<T, String> instead of IpcResponse<T>**
- **Found during:** Task 2
- **Issue:** Plan specified `Result<IpcResponse<T>, String>` but `IpcResponse` does not exist in the codebase. All existing IPC commands use bare `Result<T, String>`.
- **Fix:** Followed established codebase convention with bare Result<T, String> for all 6 commands.
- **Files modified:** `studio/src-tauri/src/ipc/agent.rs`

**2. [Rule 3 - Blocking] SpendCapEnforcer::new() requires cap_usd argument**
- **Found during:** Task 1
- **Issue:** Plan called `SpendCapEnforcer::new()` with no args, but actual constructor requires `cap_usd: f64`.
- **Fix:** Passed `0.0` (disabled) as default, matching the documented disabled semantics.
- **Files modified:** `studio/src-tauri/src/app_state.rs`

## Known Stubs

| Stub | File | Line | Reason |
|------|------|------|--------|
| ApprovalRouter queue resolution | ipc/agent.rs | submit_approval | ApprovalRouter is a Phase 10 stub with no queue or engine channel. submit_approval applies permission side-effects only. Full queue wiring lands when engine dispatches real approval requests. |

## Verification Results

- `cargo check -p helios-studio`: PASS (clean compile)
- `cargo test -p helios-studio --lib ipc`: 57 tests pass
- 6 `#[tauri::command]` annotations in agent.rs confirmed
- submit_approval has tool_name parameter (B-1 fix verified)
- get_agent_cost returns CostSummary (W-3 fix verified)
- permission_mode read-lock in session.rs (AGT-02 verified)
- plan_mode_injection test passes (W-4 fix verified)
