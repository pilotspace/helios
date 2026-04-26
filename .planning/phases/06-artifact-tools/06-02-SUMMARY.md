---
phase: 06-artifact-tools
plan: 02
subsystem: tools-artifact
tags: [artifact-tools, tool-trait, tdd, mvcc]
dependency_graph:
  requires: [06-01]
  provides: [ArtifactCreate, ArtifactUpdate, synthetic_error_stream]
  affects: [06-03, 06-04, 06-05]
tech_stack:
  added: []
  patterns: [tool-body-schema-validation, synthetic-error-stream, arc-dyn-port]
key_files:
  created:
    - crates/helios-tools-artifact/src/tools/create.rs
    - crates/helios-tools-artifact/src/tools/update.rs
  modified:
    - crates/helios-tools-artifact/src/tools/mod.rs
decisions:
  - "ctx.call_id uses .expect() per R-03 contract (not fallback to ToolCallId::new())"
  - "synthetic_error_stream shared helper placed in tools/mod.rs for reuse by Plans 03-05"
  - "Port errors produce {error: port_error, detail: ...} distinct from schema_invalid"
metrics:
  duration: 394s
  completed: 2026-04-25T18:12:20Z
  tasks: 2/2
  files: 3
---

# Phase 06 Plan 02: ArtifactCreate + ArtifactUpdate Summary

ArtifactCreate and ArtifactUpdate tools implementing the helios-core Tool trait, backed by Arc<dyn ArtifactPort>, with tool-body JSON Schema validation and synthetic error streams matching the dispatcher's shape.

## One-liner

ArtifactCreate returns {artifact_id, version_id, renderer}; ArtifactUpdate creates MVCC versions returning {version_id, version_number}; both self-validate via JSON Schema in run() body.

## What was built

### Task 1: ArtifactCreate (ATOOL-01)

- `ArtifactCreate` struct holding `Arc<dyn ArtifactPort>` with `Tool` trait impl
- `name()` returns `"ArtifactCreate"`, `is_concurrency_safe()` returns `false`, `is_read_only()` returns `false`
- `run()` body validates input against `schema_artifact_create()` before delegating to `port.create()`
- Returns `{artifact_id, version_id, renderer}` without content (model context lean)
- Schema validation failures produce `Started + Finished(is_error=true)` with `{error: "schema_invalid", detail: ...}`
- Cancellation check before port call returns `ToolError::Cancelled`
- Port errors wrapped in `{error: "port_error", detail: ...}` Finished events

### Task 2: ArtifactUpdate (ATOOL-02)

- `ArtifactUpdate` struct holding `Arc<dyn ArtifactPort>` with `Tool` trait impl
- `name()` returns `"ArtifactUpdate"`, `is_concurrency_safe()` returns `false`, `is_read_only()` returns `false`
- `run()` body validates input against `schema_artifact_update()` before delegating to `port.update()`
- Parses `artifact_id` via `FromStr` with `"art_"` prefix validation (threat T-06-05)
- Optional `description` field flows through to port
- Returns `{version_id, version_number}` without content
- Nonexistent artifact produces `is_error=true` with port error detail

### Shared: synthetic_error_stream helper

- `tools/mod.rs` now exports `pub(crate) fn synthetic_error_stream(call_id, error, detail)` producing `Started + Finished(is_error=true)` matching the dispatcher's exact JSON shape
- Reusable by Plans 06-03 through 06-05 (get, list, diff tools)

## Commits

| Task | Commit | Description |
|------|--------|-------------|
| 1 | 81a8f3c | feat(06-02): implement ArtifactCreate tool with TDD (ATOOL-01) |
| 2 | 68670a6 | feat(06-02): implement ArtifactUpdate tool with TDD (ATOOL-02) |

## Test Results

8 tests passing across both tools:

- `test_create_name_and_flags` -- name, concurrency, read-only flags, schema parse
- `test_create_valid_input_returns_artifact_ids` -- full happy path with event stream
- `test_create_invalid_input_returns_schema_invalid_error` -- empty input rejection
- `test_create_cancellation` -- pre-cancelled token returns ToolError::Cancelled
- `test_update_name_and_flags` -- name, concurrency, read-only flags, schema parse
- `test_update_valid_input_creates_new_version` -- creates v2, returns version_number=2
- `test_update_nonexistent_artifact_returns_error` -- port error for missing artifact
- `test_update_invalid_input_returns_schema_invalid_error` -- empty input rejection

```
cargo test -p helios-tools-artifact --lib -- tools::create::tests tools::update::tests
8 passed, 22 filtered out
```

Clippy: clean (`cargo clippy -p helios-tools-artifact -- -D warnings`)

## Deviations from Plan

None -- plan executed exactly as written.

## Known Stubs

None -- both tools are fully implemented with complete error handling paths.

## Decisions Made

1. **ctx.call_id resolution**: Used `.expect()` per R-03 contract rather than the `unwrap_or_else(|| ToolCallId::new())` fallback pattern seen in helios-tools' Read tool. The plan explicitly mandates this to surface R-03 contract violations.
2. **synthetic_error_stream placement**: Placed in `tools/mod.rs` as `pub(crate)` for reuse across all 5 artifact tools. The plan authorized either tool-level or module-level placement.
3. **Port error shape**: Port failures produce `{error: "port_error", detail: ...}` to distinguish from schema validation errors (`schema_invalid`). This gives consumers a clear signal about failure source.

## Threat Mitigations Applied

| Threat | Mitigation |
|--------|-----------|
| T-06-01 (Tampering) | Server-side version_id minting in store; caller only provides artifact_id |
| T-06-02 (DoS) | Schema-level maxLength: 1048576 on content field enforced in tool body |
| T-06-05 (Spoofing) | ArtifactId parsed via FromStr with "art_" prefix validation before port call |

## Self-Check: PASSED

- [x] crates/helios-tools-artifact/src/tools/create.rs exists
- [x] crates/helios-tools-artifact/src/tools/update.rs exists
- [x] crates/helios-tools-artifact/src/tools/mod.rs exists
- [x] .planning/phases/06-artifact-tools/06-02-SUMMARY.md exists
- [x] Commit 81a8f3c found in git log
- [x] Commit 68670a6 found in git log
