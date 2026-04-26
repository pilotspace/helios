---
phase: 05-model-providers-byok
plan: 03
subsystem: studio-resilience
tags: [circuit-breaker, retry, fallback, resilience, tdd]
dependency_graph:
  requires: [05-02]
  provides: [ResilientModelWrapper, CircuitBreaker, CircuitState, ResilienceConfig, ResilienceEvent]
  affects: [studio/src-tauri/src/services/resilience.rs, studio/src-tauri/src/services/mod.rs]
tech_stack:
  added: [async-trait (workspace dep for helios-studio)]
  patterns: [circuit-breaker-state-machine, exponential-backoff-retry, cancellation-aware-sleep, watch-channel-events]
key_files:
  created:
    - studio/src-tauri/src/services/resilience.rs
  modified:
    - studio/src-tauri/src/services/mod.rs
    - studio/src-tauri/Cargo.toml
decisions:
  - Circuit breaker uses std::sync::Mutex for thread safety (not tokio::sync::Mutex) with scope-bound guard pattern to prevent .await while holding lock
  - Custom test doubles (FailingThenOkModel, AlwaysFailModel) created inline since MockModel only scripts success responses
  - watch channel chosen for event emission (single-value latest-wins semantics, cheap cloning for UI subscribers)
  - is_retryable_error classifies errors by string matching on 429/rate_limit/502/503/504
metrics:
  duration: 12m 18s
  completed: 2026-04-25
  tasks: 2/2
  tests: 20
  files_created: 1
  files_modified: 2
---

# Phase 5 Plan 3: Resilience Layer (CircuitBreaker + ResilientModelWrapper) Summary

**Circuit breaker state machine with exponential-backoff retry, graceful fallback chain, cancellation support, and watch-channel event emission for UI**

## Task Summary

| Task | Name | Type | Commit(s) | Files |
|------|------|------|-----------|-------|
| 1 | CircuitBreaker state machine TDD | auto/tdd | `4d006b7` (RED), `c768447` (GREEN) | resilience.rs, mod.rs |
| 2 | ResilientModelWrapper with retry + fallback TDD | auto/tdd | `0c25932` (RED), `b0ba50f` (GREEN) | resilience.rs, Cargo.toml |

## Implementation Details

### CircuitBreaker (Task 1)

Thread-safe state machine with `Mutex<CircuitInner>`:
- **Closed**: requests pass through; failure counter increments on errors
- **Open**: requests blocked; entered after `failure_threshold` consecutive failures; carries `opened_at` timestamp
- **HalfOpen**: entered from Open after `pause_duration` expires; single probe allowed; success -> Closed, failure -> Open (fresh timestamp)
- Observable: `state()` returns current state, `time_until_probe()` returns remaining pause duration
- All parameters configurable via `ResilienceConfig`

### ResilientModelWrapper (Task 2)

Drop-in `Model` wrapper with three defense layers:
1. **Circuit breaker gate**: if circuit open, immediately try fallback or return circuit-open error
2. **Retry loop**: exponential backoff (initial * multiplier^n, capped at max_backoff) with cancellation-aware sleep via `tokio::select!`
3. **Fallback chain**: optional secondary model tried when primary circuit open OR all retries exhausted

Event emission via `watch::Sender<Option<ResilienceEvent>>`:
- `RateLimited { retry_after_ms }` on 429/rate_limit detection
- `RetryAttempt { attempt, max }` on each retry
- `CircuitOpened { probe_in }` when circuit transitions to Open
- `FallingBack { from, to }` when fallback model activated

Error classification: `is_retryable_error()` checks for 429, rate_limit, 502, 503, 504 in error message string.

## TDD Gate Compliance

| Gate | Commit | Status |
|------|--------|--------|
| Task 1 RED | `4d006b7` test(05-03): add failing tests for CircuitBreaker | 7/10 tests fail |
| Task 1 GREEN | `c768447` feat(05-03): implement CircuitBreaker state machine | 10/10 pass |
| Task 2 RED | `0c25932` test(05-03): add failing tests for ResilientModelWrapper | 7/10 new tests fail |
| Task 2 GREEN | `b0ba50f` feat(05-03): implement ResilientModelWrapper | 20/20 pass |

All RED commits contain only test code + minimal scaffolding (stubs that compile but fail). All GREEN commits contain production implementation. Gate sequence verified in git log.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] Added async-trait dependency to helios-studio**
- **Found during:** Task 2 RED
- **Issue:** `async_trait` crate not in helios-studio Cargo.toml; needed for `#[async_trait]` on `impl Model for ResilientModelWrapper`
- **Fix:** `cargo add async-trait -p helios-studio` (resolved to workspace dep)
- **Files modified:** studio/src-tauri/Cargo.toml, Cargo.lock
- **Commit:** `0c25932`

**2. [Rule 3 - Blocking] Custom test doubles for error-scripting**
- **Found during:** Task 2 RED
- **Issue:** `MockModel` only scripts success responses; resilience tests need models that fail N times then succeed
- **Fix:** Created `FailingThenOkModel` (countdown failures) and `AlwaysFailModel` (always errors) inline in test module
- **Files modified:** studio/src-tauri/src/services/resilience.rs (test module)
- **Commit:** `0c25932`

**3. [Rule 1 - Bug] Test 17 fallback mock needed 2 scripted turns**
- **Found during:** Task 2 GREEN
- **Issue:** First call exhausts retries and falls back (consuming 1st turn); second call also needs fallback (circuit open). Test only had 1 scripted turn.
- **Fix:** Push 2 text turns to fallback mock
- **Files modified:** studio/src-tauri/src/services/resilience.rs (test module)
- **Commit:** `b0ba50f`

## Decisions Made

1. **std::sync::Mutex over tokio::sync::Mutex**: Circuit breaker state is small (enum + u32 + Option<Instant>) and operations are fast (no I/O). Sync mutex avoids async overhead and prevents accidental .await while holding the lock (clippy `await_holding_lock = "deny"` catches violations).

2. **watch channel for events**: `tokio::sync::watch` provides latest-value semantics (only most recent event visible) with cheap `Receiver::clone()` for multiple UI subscribers. Alternative `broadcast` channel rejected because UI only needs current state, not full history.

3. **String-based error classification**: `is_retryable_error` checks error messages for status codes/keywords. This is pragmatic given that `HeliosError::Model(ModelError(String))` wraps provider errors as strings. Future improvement: add structured error codes to `ModelError`.

## Threat Mitigations Applied

| Threat ID | Mitigation |
|-----------|------------|
| T-05-05 (DoS via retry storm) | Bounded retry count (max 4), max backoff cap (8s), circuit breaker prevents unbounded retries, cancellation token aborts waits |

## Known Stubs

None -- all code paths are fully implemented and tested.

## Self-Check: PASSED

- [x] resilience.rs exists at studio/src-tauri/src/services/resilience.rs
- [x] 05-03-SUMMARY.md exists in .planning/phases/05-model-providers-byok/
- [x] Commit 4d006b7 (Task 1 RED) found
- [x] Commit c768447 (Task 1 GREEN) found
- [x] Commit 0c25932 (Task 2 RED) found
- [x] Commit b0ba50f (Task 2 GREEN) found
- [x] All 20 tests pass
- [x] Clippy clean
- [x] Formatting clean
