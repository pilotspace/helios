---
phase: 11-mcp-integration
plan: "02"
subsystem: helios-mcp
tags: [mcp, transport, in-process, rmcp, tokio-mpsc]
dependency_graph:
  requires: []
  provides: [InProcessTransportPair, ClientTransport, ServerTransport]
  affects: [crates/helios-mcp]
tech_stack:
  added: [tokio-stream (workspace dep added to helios-mcp)]
  patterns: [SinkStreamTransport<PollSender<Msg>, ReceiverStream<Msg>>, mpsc channel pair]
key_files:
  created:
    - crates/helios-mcp/src/inprocess.rs
  modified:
    - crates/helios-mcp/src/lib.rs
    - crates/helios-mcp/Cargo.toml
decisions:
  - "Used SinkStreamTransport<PollSender<M>, ReceiverStream<M>> — available unconditionally (no feature gate)"
  - "ClientTransport sends ClientJsonRpcMessage, receives ServerJsonRpcMessage (matching RoleClient Tx/Rx)"
  - "ServerTransport sends ServerJsonRpcMessage, receives ClientJsonRpcMessage (matching RoleServer Tx/Rx)"
  - "Tests use Transport::send/receive methods not futures::SinkExt/StreamExt because SinkStreamTransport implements Transport<Role>, not futures::Stream"
  - "tokio-stream added to helios-mcp Cargo.toml (was in workspace but not in crate deps)"
metrics:
  duration: "~10 minutes"
  completed: "2026-04-26"
  tasks_completed: 1
  files_modified: 3
---

# Phase 11 Plan 02: InProcessTransportPair Summary

TDD implementation of `InProcessTransportPair` — two tokio mpsc channels wrapped in rmcp's `SinkStreamTransport` providing bidirectional in-process MCP transport with zero network overhead.

## One-liner

Zero-overhead in-process MCP transport pair using two tokio mpsc channels wrapped in `SinkStreamTransport<PollSender<M>, ReceiverStream<M>>` with asymmetric `ClientJsonRpcMessage` / `ServerJsonRpcMessage` types matching rmcp's `RoleClient` / `RoleServer`.

## What Was Built

### `crates/helios-mcp/src/inprocess.rs` (created)

- `InProcessTransportPair` struct with `new(buffer: usize)`, `with_default_buffer()`, and `split()`
- `ClientTransport` type alias: `SinkStreamTransport<PollSender<ClientJsonRpcMessage>, ReceiverStream<ServerJsonRpcMessage>>`
- `ServerTransport` type alias: `SinkStreamTransport<PollSender<ServerJsonRpcMessage>, ReceiverStream<ClientJsonRpcMessage>>`
- `DEFAULT_BUFFER_SIZE: usize = 64` constant
- 7 unit/async tests (TDD)

### `crates/helios-mcp/src/lib.rs` (modified)

- Added `pub mod inprocess;`
- Added `pub use inprocess::InProcessTransportPair;`

### `crates/helios-mcp/Cargo.toml` (modified)

- Added `tokio-stream = { workspace = true }` (was missing — Rule 3 auto-fix)

## Exact rmcp Message Types (for Plans 04-05 reference)

| Transport half | Sink item (sends) | Stream item (receives) | Role |
|---|---|---|---|
| `ClientTransport` | `rmcp::model::ClientJsonRpcMessage` | `rmcp::model::ServerJsonRpcMessage` | `RoleClient` |
| `ServerTransport` | `rmcp::model::ServerJsonRpcMessage` | `rmcp::model::ClientJsonRpcMessage` | `RoleServer` |

**Type expansion:**
- `ClientJsonRpcMessage = JsonRpcMessage<ClientRequest, ClientResult, ClientNotification>`
- `ServerJsonRpcMessage = JsonRpcMessage<ServerRequest, ServerResult, ServerNotification>`

**rmcp Transport trait usage (Plans 04-05 note):**
`SinkStreamTransport` implements `Transport<Role>` (rmcp's own trait), NOT `futures::Stream` or `futures::Sink`. Plans 04-05 must use `Transport::send()` and `Transport::receive()` when driving the transport directly. rmcp's `serve_client()` / `serve_server()` accept `IntoTransport<Role, E, A>` — `SinkStreamTransport` satisfies this via blanket impl.

## TDD Gate Compliance

| Gate | Commit | Status |
|---|---|---|
| RED (test) | `216afbb` — `test(11-02): add failing tests for InProcessTransportPair (RED)` | PASS — 26 compile errors confirmed |
| GREEN (feat) | `6b9c769` — `feat(11-02): implement InProcessTransportPair (GREEN)` | PASS — 8 tests pass |

## Test Results

```
cargo test -p helios-mcp -- inprocess --nocapture
8 passed, 23 filtered out
```

Tests:
1. `new_constructs_without_panic` — sync
2. `with_default_buffer_constructs` — sync
3. `split_returns_two_halves` — sync (compile-time type check)
4. `client_to_server_message_passing` — async, tokio::test
5. `server_to_client_message_passing` — async, tokio::test
6. `drop_client_sender_ends_server_stream` — async, tokio::test
7. `both_halves_are_send_static` — async, tokio::spawn check

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Added missing tokio-stream dependency**
- **Found during:** Task 1 (implementation)
- **Issue:** `tokio-stream` was in workspace `[dependencies]` but not listed in `helios-mcp/Cargo.toml`; `ReceiverStream` is only accessible when `tokio-stream` is a direct dep
- **Fix:** Added `tokio-stream = { workspace = true }` to `helios-mcp/Cargo.toml`
- **Files modified:** `crates/helios-mcp/Cargo.toml`
- **Commit:** `6b9c769`

**2. [Rule 1 - Bug] Tests used futures::SinkExt/StreamExt instead of Transport trait**
- **Found during:** First GREEN compile attempt
- **Issue:** Plan's `<interfaces>` showed `SinkExt::send()` and `StreamExt::next()` usage, but `SinkStreamTransport` implements `Transport<Role>` (rmcp trait), not `futures::Stream/Sink` directly. Compiler error: "SinkStreamTransport does not satisfy futures::Stream"
- **Fix:** Rewrote test helpers to use `<Transport as Transport<Role>>::send()` and `::receive()` directly. Also fixed `ServerNotification::ToolListChanged` → `ServerNotification::ToolListChangedNotification` (variant named after type, not field)
- **Files modified:** `crates/helios-mcp/src/inprocess.rs`
- **Commit:** `6b9c769`

## Verification

- `cargo test -p helios-mcp -- inprocess`: 8 passed
- `cargo clippy -p helios-mcp -- -D warnings`: No issues
- `cargo fmt --check -p helios-mcp`: Clean
- `InProcessTransportPair` re-exported from `crates/helios-mcp/src/lib.rs`: Yes

## Known Stubs

None — all exports are fully implemented and tested.

## Threat Flags

No new network endpoints, auth paths, or external trust boundaries introduced. All communication is in-process via tokio mpsc.

## Self-Check

- [x] `crates/helios-mcp/src/inprocess.rs` exists
- [x] `crates/helios-mcp/src/lib.rs` exports `InProcessTransportPair`
- [x] RED commit `216afbb` exists
- [x] GREEN commit `6b9c769` exists
- [x] All 8 tests pass

## Self-Check: PASSED
