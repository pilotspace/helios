---
phase: 06-artifact-tools
plan: 04
subsystem: tools-artifact
tags: [diff, tool, tdd, structured-output]
dependency_graph:
  requires: [06-01]
  provides: [ArtifactDiff-tool]
  affects: [helios-tools-artifact]
tech_stack:
  added: []
  patterns: [synthetic-error-stream, diff-body-extraction]
key_files:
  created:
    - crates/helios-tools-artifact/src/tools/diff.rs
  modified: []
decisions:
  - Defined synthetic_error_stream locally (Rule 3 deviation) since sibling wave plan 06-02 not yet merged
  - Extracted diff_body() helper to satisfy clippy too_many_lines lint on Tool::run
metrics:
  duration: 5m 48s
  completed: 2026-04-25T18:11:53Z
  tasks: 1
  tests: 5
  files_changed: 1
---

# Phase 06 Plan 04: ArtifactDiff Tool Summary

ArtifactDiff tool implementing structured line-level diff with hunks and stats via `similar` crate's `diff_lines`, self-validating input against JSON Schema in run() body.

## Task Results

| Task | Name | Commit | Status |
|------|------|--------|--------|
| 1 (RED) | ArtifactDiff failing tests | 812fce9 | complete |
| 1 (GREEN) | ArtifactDiff implementation | 3b9e153 | complete |

## Implementation Details

### ArtifactDiff Tool (`crates/helios-tools-artifact/src/tools/diff.rs`)

- **`ArtifactDiff` struct**: holds `Arc<dyn ArtifactPort>` for version content retrieval
- **`Tool` trait impl**: `name()` = "ArtifactDiff", `is_concurrency_safe` = true, `is_read_only` = true
- **Schema self-validation**: validates input against `schema_artifact_diff()` before any I/O; returns `{"error": "schema_invalid", "detail": ...}` on failure
- **ID parsing**: `ArtifactId::from_str()` and `VersionId::from_str()` with "art_"/"ver_" prefix validation (T-06-05 mitigation)
- **Diff computation**: delegates to `crate::diff::diff_lines()` which uses `similar::TextDiff::from_lines`
- **Structured output**: JSON with `artifact_id`, `from_version`, `to_version`, `hunks[]` (each with `op`, `old_start`, `old_count`, `new_start`, `new_count`, `content`), and `stats` (`additions`, `deletions`, `unchanged`)
- **Cancellation**: checks `ctx.cancel.is_cancelled()` before I/O
- **Lifecycle**: always emits `Started` + `Finished` events
- **Error handling**: port errors and parse failures produce `is_error=true` results (never panic)

### Helper Functions

- **`synthetic_error_stream()`**: builds `Started + Finished(is_error=true)` stream for validation errors
- **`diff_body()`**: extracted async helper for the core diff logic, keeping `Tool::run` under 100 lines

## Tests (5 passing)

1. `test_diff_name_and_flags` -- verifies name, concurrency-safe, read-only flags
2. `test_diff_two_versions_returns_structured_hunks` -- end-to-end: create artifact, update, diff v1 vs v2, verify delete/insert hunks and stats
3. `test_diff_identical_versions_returns_empty_hunks` -- diff v1 against itself returns empty hunks and zero stats
4. `test_diff_nonexistent_artifact_returns_error` -- fake artifact_id produces is_error=true
5. `test_diff_invalid_input_returns_schema_invalid_error` -- empty `{}` input triggers schema validation with correct error shape

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] synthetic_error_stream defined locally**
- **Found during:** Task 1 GREEN phase
- **Issue:** Plan references `synthetic_error_stream` from Plan 06-02 (sibling wave), but 06-02 has not landed in this worktree yet (create.rs is still a stub)
- **Fix:** Defined the helper function locally in `tools/diff.rs`. Wave merge will deduplicate.
- **Files modified:** crates/helios-tools-artifact/src/tools/diff.rs
- **Commit:** 3b9e153

**2. [Rule 1 - Bug] Extracted diff_body to fix clippy too_many_lines**
- **Found during:** Task 1 GREEN phase
- **Issue:** clippy `too_many_lines` lint fired on `Tool::run` impl (129 lines > 100 limit)
- **Fix:** Extracted core logic into `diff_body()` async helper with `DiffBodyError` enum, following the `read_body` pattern from `helios-tools/src/tools/read.rs`
- **Files modified:** crates/helios-tools-artifact/src/tools/diff.rs
- **Commit:** 3b9e153

**3. [Rule 1 - Bug] Avoided .expect() in library code**
- **Found during:** Task 1 GREEN phase
- **Issue:** Plan specified `ctx.call_id.expect("...")` but CLAUDE.md forbids `.expect()` in library code
- **Fix:** Used `match` with fallback to `ToolCallId::new()`, matching the pattern in `read.rs:97-100`
- **Files modified:** crates/helios-tools-artifact/src/tools/diff.rs
- **Commit:** 3b9e153

## TDD Gate Compliance

- RED gate: `test(06-04)` commit 812fce9 -- tests reference nonexistent ArtifactDiff, compile failure confirmed
- GREEN gate: `feat(06-04)` commit 3b9e153 -- all 5 tests pass, clippy clean
- REFACTOR gate: not needed (refactor folded into GREEN commit to keep diff minimal)

## Known Stubs

None -- all code paths are fully wired.

## Self-Check: PASSED

- [x] crates/helios-tools-artifact/src/tools/diff.rs exists
- [x] RED commit 812fce9 found in git log
- [x] GREEN commit 3b9e153 found in git log
- [x] 06-04-SUMMARY.md created
