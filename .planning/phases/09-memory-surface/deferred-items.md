# Phase 9: Memory Surface — Deferred Items

## Pre-existing Test Failures (Out of Scope)

### 1. session-store.test.ts: getGroupedSessions uses Date.now() instead of fixed NOW

- **File:** `studio/src-ui/src/stores/__tests__/session-store.test.ts:313`
- **Test:** `useSessionStore getGroupedSessions returns grouped sessions from store state`
- **Error:** `AssertionError: expected [ 'pinned', 'yesterday' ] to include 'today'`
- **Root cause:** Test creates a session with `updatedAt: TODAY_START + 1000` (2026-04-25T00:00:01Z) but `getGroupedSessions()` in the store calls `groupSessionsByTime(sessions)` without passing the fixed `NOW` reference. The time-bucket logic uses `Date.now()` which drifts from the test's fixed reference timestamp.
- **Discovered during:** Plan 09-02 execution (test infrastructure validation)
- **Recommendation:** Either pass `NOW` to `getGroupedSessions()` or mock `Date.now` in this test case.
