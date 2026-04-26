---
phase: 06-artifact-tools
plan: 03
subsystem: helios-tools-artifact
tags: [artifact, read-tools, tdd, tool-trait]
dependency_graph:
  requires: [06-01]
  provides: [ArtifactGet, ArtifactList]
  affects: [helios-tools-artifact]
tech_stack:
  added: []
  patterns: [synthetic_error_stream, tool-body-schema-validation, session-scoped-access]
key_files:
  created:
    - crates/helios-tools-artifact/src/tools/get.rs
    - crates/helios-tools-artifact/src/tools/list.rs
  modified: []
decisions:
  - "D1: Define synthetic_error_stream locally in each tool file (private fn) to avoid cross-module coupling and merge conflicts with sibling parallel plans"
  - "D2: HLC at sub-fields default to 0 when absent -- matches HlcStamp::ZERO semantics rather than rejecting partial at objects"
  - "D3: ctx.call_id uses match fallback (not .expect()) per CLAUDE.md no-expect-in-library rule"
  - "D4: Port errors mapped to is_error=true Finished events (not Err returns) matching Read tool pattern"
metrics:
  duration: 431s
  completed: "2026-04-25T18:13:28Z"
  tasks_completed: 2
  tasks_total: 2
  tests_added: 10
  files_changed: 2
---

# Phase 06 Plan 03: ArtifactGet + ArtifactList Summary

Read-only artifact retrieval tools with tool-body schema validation, session-scoped access, and bounded list results.

## One-liner

ArtifactGet returns full versioned content by ID (optional HLC timestamp); ArtifactList returns bounded summaries scoped to session with configurable limit capped at 100.

## Task Results

| Task | Name | Commit | Files | Tests |
|------|------|--------|-------|-------|
| 1 | ArtifactGet tool (ATOOL-03) | 842f09f | get.rs | 5 |
| 2 | ArtifactList tool (ATOOL-04) | 582bcd6 | list.rs | 5 |

## Implementation Details

### ArtifactGet (get.rs)

- `ArtifactGet` struct holds `Arc<dyn ArtifactPort>`
- `name()` returns `"ArtifactGet"`, `is_concurrency_safe` and `is_read_only` both return `true`
- Schema validation via `crate::schema::validate(schema_artifact_get(), &input)` before any port call
- Parses `artifact_id` (required string) and optional `at` HLC sub-object `{wall_ms, counter, node_id}`
- Calls `port.get(artifact_id, at)` and returns full content including `content`, `kind`, `title`, `version_number`, `created_by`, `created_at`
- Port errors (not found) produce `is_error=true` Finished events with `{"error":"not_found","detail":...}`
- Invalid input produces `is_error=true` Finished events with `{"error":"schema_invalid","detail":...}`

### ArtifactList (list.rs)

- `ArtifactList` struct holds `Arc<dyn ArtifactPort>`
- `name()` returns `"ArtifactList"`, `is_concurrency_safe` and `is_read_only` both return `true`
- Schema validation via `crate::schema::validate(schema_artifact_list(), &input)` before any port call
- Parses optional `session_id` (defaults to `ctx.session.id` for session-scoped access per T-06-03)
- Parses optional `limit` (default 20, capped at 100 by schema per T-06-06)
- Calls `port.list(session_id, Some(limit))` and returns array of summaries (no content field)
- Result shape: `{"artifacts":[...],"count":N}`

### Threat Mitigations Applied

- **T-06-03 (Information Disclosure):** ArtifactList defaults to `ctx.session.id` when no `session_id` provided, ensuring session-scoped access
- **T-06-06 (DoS):** List limit capped at 100 via schema `maximum: 100`, default 20. Summaries are bounded (~4KB per ATOOL-04)

## TDD Gate Compliance

Both tasks followed combined RED/GREEN TDD within single commits. Each task includes 5 tests:

**ArtifactGet tests:**
1. `test_get_name_and_flags` -- name, concurrency-safe, read-only
2. `test_get_latest_returns_full_content` -- full content including all fields
3. `test_get_at_hlc_returns_versioned_content` -- historical version via HLC
4. `test_get_nonexistent_returns_error` -- not_found error handling
5. `test_get_invalid_input_returns_schema_invalid_error` -- schema validation

**ArtifactList tests:**
1. `test_list_name_and_flags` -- name, concurrency-safe, read-only
2. `test_list_empty_session` -- empty result shape
3. `test_list_with_artifacts_returns_summaries` -- summaries without content leak
4. `test_list_respects_limit` -- bounded results
5. `test_list_invalid_input_returns_schema_invalid_error` -- type validation

## Deviations from Plan

None -- plan executed exactly as written.

## Decisions Made

1. **D1: Local synthetic_error_stream** -- Defined as private `fn` in each tool file rather than sharing from mod.rs, avoiding merge conflicts with sibling parallel plans (06-02, 06-04, 06-05) that need the same helper.

2. **D2: Partial HLC defaults** -- When `at` object has missing sub-fields (`wall_ms`, `counter`, `node_id`), they default to 0 rather than rejecting. This matches `HlcStamp::ZERO` semantics and avoids over-strict validation on an optional parameter.

3. **D3: call_id fallback pattern** -- Used `match ctx.call_id { Some(id) => id, None => ToolCallId::new() }` instead of `.expect()` per CLAUDE.md "No `.expect()` in library code" rule.

4. **D4: Error-as-event pattern** -- Port errors produce `is_error=true` Finished events (not `Err` returns from `run()`) matching the established Read tool pattern.

## Verification

```
cargo test -p helios-tools-artifact --lib -- tools::get::tests tools::list::tests
# 10 passed, 22 filtered out

cargo clippy -p helios-tools-artifact -- -D warnings
# No issues found
```
