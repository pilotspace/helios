---
phase: 03-chat-composer-streaming
plan: "04"
subsystem: studio-ipc
tags: [tauri, ipc, streaming, channel, cancellation, tdd, react-hooks, zustand]
dependency_graph:
  requires: [03-01, 03-02, 03-03]
  provides: [send_message-ipc, stop_session-ipc, useEventStream-hook, composer-ipc-wiring]
  affects: [studio/src-tauri/src/ipc/session.rs, studio/src-ui/src/hooks/use-event-stream.ts, studio/src-ui/src/components/chat/Composer.tsx]
tech_stack:
  added:
    - helios-provider dep in helios-studio (MockModel for Phase 3 streaming)
    - futures workspace dep in helios-studio (StreamExt for stream iteration)
    - uuid workspace dep in helios-studio (session/message ID generation)
  patterns:
    - tokio::select! for CancellationToken-aware stream loop
    - Post-loop single AssistantMessage emit (avoids double-send bug)
    - handleEvent pure factory export for TDD without React
    - 24ms setInterval batch timer started in sendMessage, stopped on terminal events
key_files:
  created:
    - studio/src-ui/src/hooks/use-event-stream.ts
    - studio/src-ui/src/hooks/__tests__/use-event-stream.test.ts
  modified:
    - studio/src-tauri/src/ipc/session.rs
    - studio/src-tauri/src/lib.rs
    - studio/src-tauri/Cargo.toml
    - studio/src-ui/src/ipc/bindings.ts
    - studio/src-ui/src/components/chat/Composer.tsx
decisions:
  - Post-loop AssistantMessage send: text_turn ends with MessageStop which breaks the loop; sending inside MessageStop arm AND in post-loop fallback produces two events. Fixed by using a single post-loop send guarded by !was_cancelled.
  - handleEvent pure factory: exported so unit tests exercise the batching logic without React/jsdom renderHook dependency. Avoids requiring @testing-library/react.
  - T-03-09 concurrent session guard: send_message returns Err if active_session is already Some; clears in all exit paths via clear_session closure spawning a fire-and-forget tokio task.
  - ChatPane.tsx unchanged: MessageList was already wired in Plan 03-03. No further changes needed.
metrics:
  duration_minutes: 35
  completed_at: "2026-04-25T10:58:48Z"
  tasks_completed: 4
  tasks_total: 4
  files_created: 2
  files_modified: 5
  tests_added: 8
  tests_total_after: 59
---

# Phase 03 Plan 04: Backend send_message IPC + useEventStream Hook Summary

One-liner: MockModel streaming pipeline bridged end-to-end — Tauri IPC `send_message` streams `TextDelta` events through `Channel<StudioEvent>` with `CancellationToken` abort; React `useEventStream` hook batches tokens at 24ms intervals into Zustand stores; Composer wired to IPC for send and stop.

## Tasks Completed

| # | Name | Commit | Files |
|---|------|--------|-------|
| 1 | Add send_message + stop_session IPC commands | a3dccdc | session.rs, lib.rs, Cargo.toml, bindings.ts |
| 2 (RED) | Failing tests for useEventStream | e117e82 | use-event-stream.test.ts |
| 2 (GREEN) | Implement useEventStream hook | 87f2f97 | use-event-stream.ts, use-event-stream.test.ts |
| 3 | Wire Composer to useEventStream | 4c3c5f0 | Composer.tsx |
| 4 | Visual verification | ⚡ Auto-approved (auto_advance=true) | — |
| fmt | cargo fmt normalization (CLAUDE.md) | 93d7e2d | session.rs, lib.rs |

## What Was Built

### Backend (Rust)

**`send_message` IPC command** (`studio/src-tauri/src/ipc/session.rs`):
- Creates `CancellationToken` + `ActiveSession`, stored in `AppState.active_session`
- T-03-09: guards against concurrent sessions — returns `Err` if already active
- Emits `PhaseStart { phase: "act" }` before streaming begins
- Constructs `MockModel::builder().push_text_turn(&response_text).build()` with an echo+markdown response demonstrating the pipeline
- Streaming loop uses `tokio::select!` on `cancel.cancelled()` vs `stream.next()` — CancellationToken observed within one poll cycle
- Post-loop terminal logic: cancelled → `Error { code: "cancelled" }`, otherwise → single `AssistantMessage` + `PhaseComplete`
- `clear_session` closure spawns a fire-and-forget task to clear `active_session` in all exit paths

**`stop_session` IPC command**:
- Reads `active_session`, calls `CancellationToken::cancel()` (idempotent — T-03-10 accepted)
- Returns `Err("No active session")` if called after stream completes

**Bindings regenerated** — `sendMessage(content, channel)` and `stopSession()` now in `bindings.ts`.

### Frontend (TypeScript)

**`useEventStream` hook** (`studio/src-ui/src/hooks/use-event-stream.ts`):
- `BATCH_INTERVAL_MS = 24` constant exported for testability
- `handleEvent(stopTimer)` pure factory exported for unit tests (no React dependency)
- `useEventStream()` hook: `sendMessage` adds assistant placeholder, starts streaming state, starts 24ms `setInterval`, creates `Channel<StudioEvent>`, invokes `commands.sendMessage`
- `stopGeneration`: calls `commands.stopSession()`, falls back to local `interrupt()` on IPC error
- T-03-11: `useEffect` cleanup calls `stopBatchTimer` on unmount

**Composer.tsx wired**:
- `handleSend`: async, calls `sendMessage(userContent)` after adding user message and resetting composer
- `handleStop`: async, calls `stopGeneration()` (was local `interrupt()` placeholder)
- Global `Cmd+Shift+.`: calls `void stopGeneration()` with `stopGeneration` in dep array (was calling `useStreamStore.getState().interrupt()` directly, bypassing IPC cancel)

## Deviations from Plan

### Auto-fixed Issues

**[Rule 1 - Bug] Double AssistantMessage send in plan pseudocode**
- **Found during:** Task 1 implementation (advisor pre-review)
- **Issue:** Plan code sent `AssistantMessage` inside `MessageStop` arm AND again in a "defensive fallback" post-loop. Since `text_turn` always ends with `MessageStop`, the fallback fired every successful run → two `AssistantMessage` events on the channel.
- **Fix:** Removed inline send in `MessageStop` arm. Post-loop logic sends single `AssistantMessage` guarded by `!was_cancelled`. `was_cancelled: bool` flag tracks cancellation path.
- **Files modified:** `studio/src-tauri/src/ipc/session.rs`
- **Commit:** a3dccdc

**[Rule 2 - Missing dep] helios-provider not in studio Cargo.toml**
- **Found during:** Task 1 pre-implementation scan
- **Issue:** `helios-provider` was not a dependency of `helios-studio`, preventing `MockModel` import.
- **Fix:** Added `helios-provider`, `futures`, `uuid` to `studio/src-tauri/Cargo.toml`. Also added `features = ["testing"]` to `helios-core` dep so `MockModel::push_text_turn` (which calls `helios_core::testing::text_turn`) works outside `#[cfg(test)]`.
- **Commit:** a3dccdc

**[Rule 2 - Missing pattern] handleEvent exported as testable pure function**
- **Found during:** Task 2 TDD RED phase
- **Issue:** Plan described hook-level tests requiring `@testing-library/react` (`renderHook`), which is not installed. Existing store tests follow pure Zustand pattern.
- **Fix:** Extracted `handleEvent(stopTimer)` as a pure factory export. Tests import it directly and exercise all 8 batching behaviors without React. `@testing-library/react` not added.
- **Commit:** 87f2f97

**[Rule 3 - Scope] ChatPane.tsx already wired from Plan 03-03**
- **Found during:** Task 3
- **Issue:** Plan instructed adding `MessageList` to ChatPane. It was already wired in Plan 03-03.
- **Action:** No change made. Documented.

## TDD Gate Compliance

| Gate | Commit | Status |
|------|--------|--------|
| RED (failing test) | e117e82 | PASS — `Cannot find module '/src/hooks/use-event-stream'` confirmed |
| GREEN (impl passes) | 87f2f97 | PASS — 8/8 tests pass |
| REFACTOR | — | Not needed — implementation clean on first pass |

## Verification Results

```
cargo test -p helios-studio: 21 passed (3 suites)
npx tsc --noEmit:            0 errors
npx vitest run:              38 passed (0 failed)
npm run build:               ✓ built in 1.51s (chunk size warning only — expected)
```

## Known Stubs

- `MockModel` response in `send_message`: Phase 3 echo+markdown demo. Phase 5 (BYOK) wires real Anthropic/OpenAI providers.
- 15ms inter-token sleep in `send_message`: simulates realistic streaming cadence. Removed in Phase 5 (real providers have natural latency).
- `addAssistantMessage(messageId, 'mock-studio')` in `useEventStream.sendMessage`: model name is hardcoded. Phase 5 sources this from the selected provider.

## Threat Surface Scan

No new network endpoints, auth paths, or schema changes introduced beyond the plan's threat model. `send_message` and `stop_session` are local Tauri IPC commands (WebView → Rust process), not network boundaries. T-03-09, T-03-10, T-03-11, T-03-12 all addressed as documented.

## Self-Check: PASSED

| Item | Status |
|------|--------|
| `use-event-stream.ts` | FOUND |
| `use-event-stream.test.ts` | FOUND |
| `03-04-SUMMARY.md` | FOUND |
| commit a3dccdc (Task 1) | FOUND |
| commit e117e82 (RED gate) | FOUND |
| commit 87f2f97 (GREEN gate) | FOUND |
| commit 4c3c5f0 (Task 3) | FOUND |
| commit 93d7e2d (cargo fmt) | FOUND |
| `cargo fmt --check` (studio files) | PASS — 0 diffs in studio/ |
| `cargo xtask check-layers` | 3 pre-existing violations (helios-mcp tier, helios-cli→helios-tui); none in studio/ or Plan 03-04 scope |
