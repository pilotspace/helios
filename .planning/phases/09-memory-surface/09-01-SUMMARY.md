---
phase: 09-memory-surface
plan: 01
subsystem: memory-service
tags: [memory, service, tdd, in-memory, project-scoped]
dependency_graph:
  requires: []
  provides: [MemoryService, InMemoryMemoryStore, MemoryPort, MemoryEntry, MemorySettings, SettingsSource, CitationHit, MemoryError]
  affects: [studio/src-tauri/src/services/mod.rs]
tech_stack:
  added: []
  patterns: [Arc-dyn-Trait port, tokio RwLock, async-trait, project-scoped source-prefix filtering]
key_files:
  created:
    - studio/src-tauri/src/services/memory.rs
  modified:
    - studio/src-tauri/src/services/mod.rs
decisions:
  - "Followed PLAN over PATTERNS: MemoryService wraps Arc<dyn MemoryPort> (not direct HashMap) for future Lunaris swap"
  - "Used tokio::sync::RwLock for InMemoryMemoryStore entries (all operations are synchronous within the lock guard scope)"
  - "recall() and search() both enforce source.starts_with(helios:transcript/{project_id}/) for cross-project isolation"
  - "list() filters by project_id field directly (not source prefix) — for project management operations"
  - "Added delete_by_project() to MemoryPort for reset_project support"
  - "Added MemoryService::store() with pause guard — plan Test 10 required service-level pause enforcement"
metrics:
  duration: "8m 30s"
  completed: "2026-04-26T03:02:26Z"
  tasks: 4
  files: 2
---

# Phase 9 Plan 01: MemoryService with Project-Scoped Recall Summary

**MemoryPort trait + InMemoryMemoryStore with project-isolated recall via source-prefix filtering and storage-path security rejection for Project configs.**

## What Was Built

1. **MemoryPort trait** (`Send + Sync + 'static`): Async trait defining the memory storage contract with 7 methods: `store`, `recall`, `delete`, `update`, `list`, `search`, `delete_by_project`.

2. **InMemoryMemoryStore**: Full in-memory implementation using `RwLock<HashMap<String, MemoryEntry>>`. Key behaviors:
   - `recall()` enforces `source.starts_with("helios:transcript/{project_id}/")` — no cross-project leakage
   - `search()` combines project-scope filtering with case-insensitive content substring matching
   - `update()` modifies content and bumps `transaction_time`
   - `delete_by_project()` removes all entries matching a project_id

3. **MemoryService**: High-level service wrapping `Arc<dyn MemoryPort>` (analogous to ArtifactManager pattern):
   - `store(entry)` — returns `Ok(None)` when project is paused, otherwise delegates to port
   - `set_storage_path(path, source)` — rejects `SettingsSource::Project` with `SecurityViolation`
   - `toggle_pause(project_id)` / `is_paused(project_id)` — per-project pause management
   - `reset_project(project_id)` — delegates to `delete_by_project()`
   - `arc_port()` — clone Arc for use outside lock guards (await-safe pattern)

4. **Data types**: `MemoryEntry` (bi-temporal: valid_time, transaction_time, superseded_at), `MemorySettings`, `SettingsSource`, `CitationHit`, `MemoryError` — all derive `specta::Type` for future TypeScript binding generation.

5. **Module registration**: Added `pub mod memory;` to `studio/src-tauri/src/services/mod.rs`.

## TDD Gate Compliance

- **RED** (`1ab865c`): 12 tests written, 7 fail (stub implementations), 5 pass (service-layer logic already complete)
- **GREEN** (`ab86003`): All 12 tests pass with full InMemoryMemoryStore implementation
- **REFACTOR** (`076ed01`): Clean up stale RED-phase comments

All three TDD gate commits present in correct order.

## Test Coverage (12 tests)

| # | Test | Validates |
|---|------|-----------|
| 1 | test_store_and_list | store persists, list returns by project_id |
| 2 | test_recall_project_isolation | recall filters by source prefix, no cross-project leakage |
| 3 | test_recall_with_query_filter | recall with query does case-insensitive substring match |
| 4 | test_delete_removes_entry | delete by id removes entry from store |
| 5 | test_update_modifies_content_and_bumps_txn_time | update changes content, bumps transaction_time |
| 6 | test_search_scoped_to_project | search matches within project scope only |
| 7 | test_set_storage_path_rejects_project_source | SecurityViolation for Project source (T-09-01) |
| 8 | test_set_storage_path_accepts_user_source | User source allowed |
| 9 | test_set_storage_path_accepts_enterprise_source | Enterprise source allowed |
| 10 | test_store_paused_project_skips_persistence | Paused project blocks storage |
| 11 | test_toggle_pause_and_reset_project | Toggle pause flips state; reset deletes all project entries |
| 12 | test_bitemporal_fields_present | valid_time, transaction_time, superseded_at preserved |

## Deviations from Plan

### Auto-additions

**1. [Rule 2 - Missing functionality] Added `delete_by_project` to MemoryPort trait**
- **Found during:** Implementation of `reset_project()` in MemoryService
- **Issue:** Plan specifies `reset_project(project_id)` on MemoryService but MemoryPort had no method to delete entries by project
- **Fix:** Added `delete_by_project(&self, project_id: &str) -> Result<usize, MemoryError>` to the trait
- **Files modified:** `studio/src-tauri/src/services/memory.rs`

**2. [Rule 1 - Bug] Added `MemoryService::store()` with pause guard, fixed vacuous Test 10**
- **Found during:** Post-implementation review
- **Issue:** Test 10 was vacuous: it asserted list is empty after never calling store (the pause check was in an `if` branch that never executed). A broken `is_paused` would still pass.
- **Fix:** Added `MemoryService::store(entry) -> Result<Option<String>, MemoryError>` that returns `Ok(None)` when paused; rewrote Test 10 to call `svc.store()` while paused (asserts None + no persistence), then unpause and verify store succeeds (asserts Some(id) + entry present).
- **Files modified:** `studio/src-tauri/src/services/memory.rs`
- **Commit:** `e9931c2`

## Commits

| Hash | Type | Description |
|------|------|-------------|
| `1ab865c` | test | RED: 12 failing tests for MemoryService |
| `ab86003` | feat | GREEN: implement MemoryService with InMemoryMemoryStore |
| `076ed01` | refactor | REFACTOR: clean up stale TDD phase comments |
| `e9931c2` | fix | Add MemoryService::store() with pause guard, fix vacuous Test 10 |

## Known Stubs

None. All methods are fully implemented with working logic.

## Threat Flags

None. All threat model mitigations (T-09-01 storage-path rejection, T-09-02 project-scoped recall) are implemented and tested.

## Self-Check: PASSED

- All created files exist on disk
- All 4 commits found (1ab865c, ab86003, 076ed01, e9931c2)
- TDD gate sequence: test -> feat -> refactor (correct order)
- No unexpected file deletions
- 12/12 tests pass
- Clippy clean (-D warnings)
