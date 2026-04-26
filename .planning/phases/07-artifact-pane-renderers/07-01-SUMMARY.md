---
phase: "07-artifact-pane-renderers"
plan: "01"
subsystem: "studio-ipc"
tags: [ipc, artifact, tauri, specta, tdd]
dependency_graph:
  requires: [helios-tools-artifact]
  provides: [artifact_get-ipc, artifact_list-ipc, plugin-store, artifact-manager-port]
  affects: [studio/src-tauri, studio/src-ui/src/ipc/bindings.ts]
tech_stack:
  added: [tauri-plugin-store]
  patterns: [arc-port-extract-before-await, inner-fn-testable-pattern]
key_files:
  created:
    - studio/src-tauri/src/ipc/artifact.rs
  modified:
    - studio/src-tauri/Cargo.toml
    - studio/src-tauri/src/app_state.rs
    - studio/src-tauri/src/events/mod.rs
    - studio/src-tauri/src/ipc/mod.rs
    - studio/src-tauri/src/lib.rs
    - studio/src-ui/src/ipc/bindings.ts
decisions:
  - "Content size limit exceeded returns Err(String), not truncation marker -- matches existing IPC error idiom"
  - "Inner helper pattern (artifact_get_inner, artifact_list_inner) for testability without Tauri State"
  - "Arc<dyn ArtifactPort> extracted via arc_port() before .await to satisfy await_holding_lock deny"
metrics:
  duration: "9m 45s"
  completed: "2026-04-25T21:59:00Z"
  tasks: 1
  files: 7
---

# Phase 7 Plan 01: Backend IPC Commands for Artifact Data Access

Artifact IPC commands (artifact_get + artifact_list) with ART-19 size-limit enforcement, ArtifactManager port wiring, enriched ArtifactCreated event, tauri-plugin-store registration, and auto-generated TypeScript bindings.

## Task Results

| Task | Name | Commit(s) | Files | Status |
|------|------|-----------|-------|--------|
| 1 (RED) | Failing tests for artifact IPC | b4d668f | 10 | PASS |
| 1 (GREEN) | Implement artifact_get/list + plugin-store | 05a7b94 | 3 | PASS |

## TDD Gate Compliance

- RED gate: `test(07-01)` commit b4d668f -- 10 behavioral tests with `todo!()` stubs, all fail
- GREEN gate: `feat(07-01)` commit 05a7b94 -- all 10 tests pass, clippy clean
- REFACTOR gate: not needed -- implementation is clean on first pass

## Implementation Details

### artifact_get IPC command
- Parses `artifact_id` string via `ArtifactId::from_str` (T-07-01 mitigation)
- Fetches latest version via `ArtifactPort::get(id, None)`
- Enforces ART-19 per-kind content size limits before serialising (T-07-02):
  - Markdown: 200 KB
  - Code, JSON, SVG, Python, CSV, Mermaid: 500 KB
  - HTML, React: 1 MB
- Returns `ArtifactResponse` with kind, title, content, version_id, version_number, created_by

### artifact_list IPC command
- Parses `session_id` string via `SessionId::from_str` (T-07-03 mitigation)
- Lists summaries via `ArtifactPort::list(session_id, None)`
- Returns `Vec<ArtifactSummaryResponse>` with id, title, kind, version_count, latest_version_id

### ArtifactManager
- Replaced empty stub with real `Arc<dyn ArtifactPort>` wrapper
- `arc_port()` method enables extracting port before `.await` (avoid holding RwLock)
- Manual `Debug` impl (ArtifactPort lacks Debug supertrait)
- Default backed by `InMemoryArtifactStore`

### StudioEvent enrichment
- `ArtifactCreated` variant gains `version_id: String` field for MVCC tracking
- Existing serde round-trip test updated to include new field

### Plugin registration
- `tauri-plugin-store` registered in `lib.rs` for downstream per-project width persistence
- `artifact_get` + `artifact_list` added to `specta_builder` `collect_commands!`

### TypeScript bindings
- `artifactGet(artifactId)` and `artifactList(sessionId)` commands generated
- `ArtifactResponse` and `ArtifactSummaryResponse` types generated
- `StudioEvent` union updated with `version_id` in `artifact_created` variant

## Decisions Made

1. **Err over truncation for oversized content**: Returning `Err(String)` when content exceeds ART-19 limits, matching the existing IPC error pattern in `session.rs`. A truncation marker would require adding `truncated: bool` to `ArtifactResponse` and changing the renderer contract.

2. **Inner helper pattern**: `artifact_get_inner` and `artifact_list_inner` accept `Arc<dyn ArtifactPort>` directly, enabling unit testing without Tauri `State`. The `#[tauri::command]` wrappers are 3-line extractors.

3. **arc_port() extraction**: `ArtifactManager::arc_port()` clones the Arc and drops the RwLock guard before any `.await`, satisfying the project-wide `clippy::await_holding_lock = "deny"` rule.

## Deviations from Plan

None -- plan executed exactly as written.

## Threat Mitigations Verified

| Threat ID | Mitigation | Verified |
|-----------|-----------|----------|
| T-07-01 | ArtifactId parsed via FromStr; malformed IDs rejected | Yes (test_artifact_get_malformed_id_returns_error) |
| T-07-02 | Content size checked against per-kind limit before response | Yes (test_content_size_limit_enforced) |
| T-07-03 | artifact_list filters by parsed SessionId | Yes (test_artifact_list_returns_summaries, test_artifact_list_empty_session) |

## Self-Check: PASSED

- All created files exist on disk
- Both commit hashes (b4d668f RED, 05a7b94 GREEN) found in git log
- All 8 acceptance criteria grep checks pass
- 102 tests pass (92 existing + 10 new artifact tests)
- Clippy clean with -D warnings
