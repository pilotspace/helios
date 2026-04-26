---
phase: 11
plan: 05
subsystem: mcp
tags: [mcp, in-process, builtin-servers, artifact, session, memory, tauri]
dependency_graph:
  requires: [11-04]
  provides: [builtin-mcp-servers, helios-artifact-mcp, helios-session-mcp, helios-memory-mcp]
  affects: [studio-app-state, mcp-manager, mcp-client]
tech_stack:
  added: []
  patterns:
    - InProcessTransportPair for in-crate MCP server/client wiring
    - ArtifactPortBridgeAdapter pattern (bridge adapter in consumer crate to avoid cycles)
    - is_builtin guard on ServerEntry to prevent deletion
    - Tauri setup-hook + tauri::async_runtime::spawn for post-start async init
key_files:
  created:
    - crates/helios-mcp/src/servers/session.rs
    - crates/helios-mcp/src/servers/memory.rs
    - crates/helios-mcp/src/servers/mod.rs
  modified:
    - crates/helios-mcp/src/client.rs
    - crates/helios-mcp/src/lib.rs
    - crates/helios-mcp/Cargo.toml
    - studio/src-tauri/src/services/mcp/manager.rs
    - studio/src-tauri/src/lib.rs
decisions:
  - ArtifactPortBridgeAdapter placed in studio crate (not helios-mcp) to avoid helios-mcp → helios-tools-artifact cycle
  - connect_inprocess() reuses existing McpClient list_tools/call_tool paths rather than a new code path
  - register_builtin_servers() uses AutoApproveGate for v1.0; Plan 10 will inject real ApprovalGate
  - init wired via tauri::async_runtime::spawn from .setup(); errors logged non-fatally
  - multi_thread flavor required for test 16 (serve_server needs concurrent task execution)
metrics:
  duration: ~90min (continuation session)
  completed: 2026-04-26T08:47:23Z
  tasks_completed: 2
  files_changed: 8
---

# Phase 11 Plan 05: Built-in In-Process MCP Servers Summary

Three in-process MCP servers (`helios-artifact`, `helios-session`, `helios-memory`) are now registered at `AppState` startup via `McpManager::register_builtin_servers()`. They start in `Connected` state and cannot be removed by user actions (T-11-05-1).

## Tasks Completed

| Task | Description | Commit |
|------|-------------|--------|
| 1 | HeliosSessionServer + HeliosMemoryServer skeleton servers with 2 unit tests each | 2d315e5 |
| 2 | McpClient::connect_inprocess, ArtifactPortBridgeAdapter, McpManager::register_builtin_servers, is_builtin guard, Tauri setup wiring, tests 15+16 | 085ebe2 |

## What Was Built

### Task 1 — Skeleton Servers

`HeliosSessionServer` and `HeliosMemoryServer` implement `rmcp::ServerHandler` with only `get_info()` overridden. The `rmcp` defaults provide:
- `list_tools()` → empty vec (MCP-06/07 deferred)
- `call_tool()` → `method_not_found` error

Each server has 2 unit tests verifying the empty-tools contract and error-on-call behavior using raw JSON-RPC transport via `InProcessTransportPair`.

`servers/mod.rs` re-exports `artifact`, `session`, `memory` submodules. `lib.rs` re-exports all three server types plus `ApprovalGate`, `ArtifactServerBridge`, `AutoApproveGate`, `serve_server`, `ServiceExt`.

### Task 2 — McpManager Wiring

**`McpClient::connect_inprocess(transport)`** — new method that runs the MCP initialize handshake over an in-process transport pair and stores the running service into `self.shared`. Reuses the same `list_tools`/`call_tool` infrastructure as external servers.

**`ServerEntry::is_builtin`** — bool field set `true` by `new_builtin()` constructor. `remove_server()` checks this flag and returns `McpError::Config("cannot be removed")` before attempting the removal.

**`ArtifactPortBridgeAdapter`** — struct in the studio crate that adapts `Arc<dyn ArtifactPort>` to the `ArtifactServerBridge` trait. Placed here to avoid a dependency cycle (`helios-mcp` cannot import `helios-tools-artifact`).

**`McpManager::register_builtin_servers(artifact_port)`** — registers all three built-in servers:
1. Creates `InProcessTransportPair`
2. Spawns server task via `serve_server(..., server_t)` (errors logged, not propagated)
3. Connects client via `client.connect_inprocess(client_t)`
4. Inserts `ServerEntry::new_builtin(config, client)` → starts `Connected`
5. Emits `Connected` status event

**Tauri `.setup()` wiring** — `lib.rs` clones the `mcp` and `artifacts` `Arc<RwLock<_>>` fields from Tauri managed state (using `tauri::Manager` trait), then calls `register_builtin_servers` from `tauri::async_runtime::spawn`. Init errors are logged but don't abort app startup.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] 11-04 artifact.rs not in worktree**
- **Found during:** Task 1 setup
- **Issue:** The worktree branch was behind; `servers/artifact.rs` from plan 11-04 was absent
- **Fix:** Extracted `artifact.rs` content from git commit `69ba39c` on the merge branch; applied only additive changes needed for plan 11-05
- **Files modified:** `crates/helios-mcp/src/servers/artifact.rs`, `servers/mod.rs`, `lib.rs`, `Cargo.toml`
- **Commit:** 2d315e5 (included in Task 1)

**2. [Rule 1 - Bug] Wrong ServerInfo constructor**
- **Found during:** Task 1 compilation
- **Issue:** `ServerInfo { name: ..., version: ... }` — fields don't exist; `ServerInfo` is an alias for `InitializeResult`
- **Fix:** Used `ServerInfo::new(capabilities).with_server_info(Implementation::new(name, version))`
- **Files modified:** `servers/session.rs`, `servers/memory.rs`

**3. [Rule 1 - Bug] Test helpers used `unimplemented!()` fake_ctx**
- **Found during:** Task 1 test compilation
- **Issue:** Initial test scaffolding called a non-existent helper
- **Fix:** Rewrote tests to use raw JSON-RPC transport (same pattern as `artifact.rs` tests)
- **Files modified:** `servers/session.rs`, `servers/memory.rs`

**4. [Rule 3 - Blocking] `rmcp` not a direct dependency of helios-studio**
- **Found during:** Task 2 — `serve_server` call in manager.rs
- **Fix:** Re-exported `serve_server` and `ServiceExt` from `helios-mcp/src/lib.rs`
- **Files modified:** `crates/helios-mcp/src/lib.rs`

**5. [Rule 1 - Bug] `tauri::State` requires `Manager` trait in scope**
- **Found during:** Task 2 — lib.rs compilation
- **Fix:** Added `use tauri::Manager as _;` import
- **Files modified:** `studio/src-tauri/src/lib.rs`

**6. [Rule 1 - Bug] Test 16 failed with single-thread runtime**
- **Found during:** Task 2 test run
- **Issue:** `serve_server` requires a concurrent executor; `#[tokio::test]` uses single-thread by default causing channel deadlock
- **Fix:** Added `#[tokio::test(flavor = "multi_thread", worker_threads = 2)]` to test 16
- **Files modified:** `studio/src-tauri/src/services/mcp/manager.rs`

**7. [Rule 1 - Bug] Clippy collapsible-if in remove_server**
- **Found during:** Clippy check
- **Fix:** Collapsed nested `if let Some(...) { if entry.is_builtin {` into single `if let ... && entry.is_builtin`
- **Files modified:** `studio/src-tauri/src/services/mcp/manager.rs`

## Known Stubs

- `HeliosSessionServer` — 0 tools; `call_tool` returns `method_not_found`. Real verbs (list, get, fork) deferred to MCP-06 (v1.1).
- `HeliosMemoryServer` — 0 tools; `call_tool` returns `method_not_found`. Real verbs (search, timeline, recall) deferred to MCP-07 (v1.1).
- `AutoApproveGate` used for `HeliosArtifactServer` in v1.0. Plan 10 will inject a real `Arc<dyn ApprovalGate>` wired to `AppState::approval`.

## Threat Surface Scan

No new network endpoints or auth paths introduced. All three servers are in-process only; `InProcessTransportPair` uses tokio channels with no network exposure.

## Self-Check: PASSED

| Item | Status |
|------|--------|
| `crates/helios-mcp/src/servers/session.rs` | FOUND |
| `crates/helios-mcp/src/servers/memory.rs` | FOUND |
| `crates/helios-mcp/src/servers/mod.rs` | FOUND |
| `.planning/phases/11-mcp-integration/11-05-SUMMARY.md` | FOUND |
| Commit `2d315e5` (Task 1) | FOUND |
| Commit `085ebe2` (Task 2) | FOUND |
| `cargo test -p helios-mcp -p helios-studio` | 284 passed, 0 failed |
| `cargo clippy -p helios-mcp -p helios-studio -- -D warnings` | No issues |
