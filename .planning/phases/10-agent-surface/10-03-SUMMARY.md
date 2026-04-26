---
phase: 10-agent-surface
plan: 03
subsystem: studio-backend
tags: [agent-services, checkpoints, permissions, cost-tracking, spend-cap]
dependency_graph:
  requires: []
  provides: [CheckpointService, PermissionCascade, CostTracker, SpendCapEnforcer, CostSummary]
  affects: [studio/src-tauri/src/services/agent.rs, studio/src-tauri/src/services/mod.rs]
tech_stack:
  added: []
  patterns: [std-sync-rwlock-for-sync-services, atomic-u64-for-lock-free-counters, keyword-destructive-detection]
key_files:
  created:
    - studio/src-tauri/src/services/agent.rs
  modified:
    - studio/src-tauri/src/services/mod.rs
decisions:
  - Used std::sync::RwLock instead of tokio::sync::RwLock to keep services synchronous and avoid await_holding_lock clippy lint
  - Destructive tool detection uses keyword matching (contains) rather than exact HashMap keys for robustness against unknown tool names
  - SpendCapEnforcer has exactly 3 variants (Continue, Warn, Downgrade) with no Stop variant -- downgrade-only design
  - CostTracker uses AtomicU64/AtomicU32 for token counters (lock-free hot path) with RwLock only for f64 cost accumulator
  - Default fallback model for spend cap downgrade is claude-4-haiku
metrics:
  duration: 7m
  completed: 2026-04-26T04:55:00Z
  tasks_completed: 2
  tasks_total: 2
  test_count: 29
---

# Phase 10 Plan 03: Agent Backend Services Summary

Four in-memory agent services (CheckpointService, PermissionCascade, CostTracker, SpendCapEnforcer) with 29 TDD tests, keyword-based destructive detection, and downgrade-only spend cap enforcement.

## Completed Tasks

| Task | Name | Commit | Files |
|------|------|--------|-------|
| RED | Failing tests for 4 agent services (29 tests) | 00e808f | agent.rs, mod.rs |
| GREEN | Full implementation -- all 29 tests pass | d53b96b | agent.rs |

## Services Implemented

### CheckpointService
- Per-turn snapshots stored in `Vec<CheckpointSnapshot>` behind `std::sync::RwLock`
- UUID-based checkpoint IDs via `uuid::Uuid::new_v4()`
- `list_checkpoints()` sorts by turn_index ascending on read
- `rewind_to()` retains target checkpoint + all earlier ones
- 6 tests covering create, get, list-sorted, rewind, clear, nonexistent-returns-None

### PermissionCascade
- 3-tier classification: Auto (read-only), Default (write/execute), Critical (destructive)
- Classification priority: always_allow > session_overrides > default_rules > keyword detection > Default fallback
- Keyword-based destructive detection: rm, delete, drop, destroy, remove, purge, wipe, truncate, force, dangerous
- T-10-05 mitigation: `add_always_allow()` rejects Critical-tier tools with error
- 9 tests covering tier classification, session overrides, always-allow, critical rejection

### CostTracker
- `AtomicU64`/`AtomicU32` for lock-free token/step accumulation
- `RwLock<f64>` for cost accumulator (f64 not atomic)
- Pricing table: claude-4-opus ($15/$75), claude-4-sonnet ($3/$15), claude-4-haiku ($0.80/$4), gpt-4o ($2.50/$10), gpt-4o-mini ($0.15/$0.60)
- Context window limits: claude-4-* = 200k, gpt-4o/gpt-4o-mini = 128k
- `summary()` returns `CostSummary` struct for IPC consumption
- 7 tests covering accumulation, totals, cost estimation, context window %, reset, summary

### SpendCapEnforcer
- Downgrade-only design: Continue (<80%), Warn (80-99%), Downgrade (>=100%)
- **No Stop variant** -- agent always continues with cheaper fallback model
- Default fallback: `claude-4-haiku`
- Cap of 0.0 disables enforcement entirely
- 7 tests covering all thresholds, disabled cap, set_cap, set_fallback_model, over-cap behavior

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 2 - Security] Added critical-tool rejection test (T-10-05)**
- **Found during:** RED phase
- **Issue:** Plan's test list (Tests 1-28) did not include a test for the T-10-05 threat mitigation (reject always-allow on Critical tools), but the threat model marks it as `mitigate`
- **Fix:** Added test 14b (`test_add_always_allow_rejects_critical`) -- total 29 tests instead of 28
- **Files modified:** studio/src-tauri/src/services/agent.rs
- **Commit:** 00e808f (RED), d53b96b (GREEN)

**2. [Rule 1 - Bug] Used std::sync::RwLock instead of tokio::sync::RwLock**
- **Found during:** GREEN phase design
- **Issue:** All service methods are synchronous (not async). Using `tokio::sync::RwLock` would require `.await` for every lock acquisition, which is unnecessary overhead and creates risk of holding async locks across yield points
- **Fix:** Used `std::sync::RwLock` throughout, keeping services fully synchronous
- **Files modified:** studio/src-tauri/src/services/agent.rs
- **Commit:** d53b96b

## TDD Gate Compliance

- RED gate: `test(studio)` commit 00e808f -- 29 tests, all fail with `unimplemented!()`
- GREEN gate: `feat(studio)` commit d53b96b -- 29 tests, all pass
- REFACTOR gate: not needed (code is clean from GREEN)

## Verification

```
cargo test -p helios-studio --lib services::agent -- --nocapture
  29 passed, 0 failed, 142 filtered out

cargo clippy -p helios-studio -- -D warnings
  No issues found
```

## Self-Check: PASSED

- [x] studio/src-tauri/src/services/agent.rs exists
- [x] studio/src-tauri/src/services/mod.rs contains `pub mod agent`
- [x] Commit 00e808f exists (RED)
- [x] Commit d53b96b exists (GREEN)
- [x] 29 tests pass
- [x] Clippy clean
