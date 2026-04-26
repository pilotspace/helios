---
phase: 01-engine-completion
plan: "02"
subsystem: helios-engine / helios_md
tags: [memory, lunaris, compose, tdd, eng-08]
dependency_graph:
  requires:
    - 01-01  # paths: frontmatter gating on HeliosMd
  provides:
    - compose_with_memory  # async 7-layer HELIOS.md composition with Lunaris facts
  affects:
    - helios-engine  # new public async method on HeliosMd
tech_stack:
  added: []
  patterns:
    - async generic method over MemoryPort trait bound (static dispatch, no Box<dyn>)
    - consolidated-facts join with newline guard
    - last-wins merge semantics for cross-layer section-header conflicts
key_files:
  created: []
  modified:
    - crates/helios-engine/src/helios_md.rs
    - crates/helios-engine/tests/helios_md_compose.rs
decisions:
  - "Layer injection order: consolidated facts pushed AFTER user layer, BEFORE project ancestors — project root wins on conflicts via last-wins merge"
  - "Empty recall is silently skipped — no empty string pushed to layers vec; output byte-identical to sync compose()"
  - "Consolidated episodes joined with newline; trailing newline appended if absent to prevent header gluing at layer boundaries"
  - "top_k=50 and source filter 'helios:consolidate/%' per threat model T-01-02-02/T-01-02-01"
  - "MockMemoryForMd placed in test file only, not in testing.rs — test-specific, not reusable infrastructure"
  - "Doc comment restructured from numbered list to bullet list to satisfy clippy::doc_lazy_continuation under -D warnings"
metrics:
  duration: "~12 minutes"
  completed: "2026-04-25T07:36:17Z"
  tasks_completed: 1
  files_modified: 2
requirements:
  - ENG-08
---

# Phase 01 Plan 02: compose_with_memory — Lunaris Consolidated Facts Layer Summary

`compose_with_memory<M: MemoryPort>()` async method on `HeliosMd` injects Lunaris consolidated facts as layer 3 in the 7-layer HELIOS.md hierarchy between user and project ancestors, with last-wins merge semantics ensuring project root always overrides consolidated content on section-header conflicts.

## What Was Built

### `crates/helios-engine/src/helios_md.rs`

New public method added to the `HeliosMd` impl block:

```rust
pub async fn compose_with_memory<M: MemoryPort>(
    &self,
    cwd: &Path,
    user_home: &Path,
    memory: &M,
    session_id: SessionId,
) -> HeliosResult<String>
```

Layer injection order:
1. `/etc/helios/HELIOS.md` (enterprise, via `read_layer`)
2. `$USER_HOME/.helios/HELIOS.md` (user, via `read_layer`)
3. Consolidated facts — `memory.recall(RecallQuery { top_k: 50, filter: "source LIKE 'helios:consolidate/%'", ... })`, episodes joined with `\n`, skipped entirely if empty
4–N. Project ancestor walk (deepest-first, root last) — identical to sync `compose()`

Final step: `merge_last_wins(&layers)` + `truncate(merged, self.max_bytes)` — same as sync path.

Sync `compose()` is completely untouched.

New imports added to `helios_md.rs`:
- `helios_core::id::SessionId`
- `helios_core::memory::RecallQuery`
- `helios_core::traits::MemoryPort`

### `crates/helios-engine/tests/helios_md_compose.rs`

Added at file top:
- `MockMemoryForMd` — test-local `MemoryPort` impl accepting `Vec<Episode>`, returns them verbatim from `recall()`, noop for all other methods (pattern from `NoopMemory` in `testing.rs`)
- `make_episode()` — helper constructing `Episode` with given source + content

Four new `#[tokio::test]` tests:

| Test | Verifies |
|------|----------|
| `test_compose_with_memory_includes_consolidated_facts` | Consolidated episode content appears alongside project HELIOS.md |
| `test_compose_with_memory_consolidated_layer_before_project` | Project wins over consolidated on `# Overlap` header (last-wins) |
| `test_compose_with_memory_empty_recall_graceful` | NoopMemory → output identical to sync `compose()` |
| `test_seven_layer_merge` | All 6 non-enterprise layers present; project root beats consolidated on `# Shared` |

## TDD Gate Compliance

| Gate | Commit | Status |
|------|--------|--------|
| RED | `fef0db5` | 4 tests added, all fail: "method not found in `HeliosMd`" |
| GREEN | `df7d110` | All 13 tests pass (9 pre-existing + 4 new) |
| REFACTOR | (folded into GREEN) | Doc comment fixed for clippy compliance |

## Acceptance Criteria

- [x] `compose_with_memory()` method exists and compiles
- [x] 4 new tests pass: consolidated included, project wins on overlap, empty recall graceful, 7-layer merge
- [x] All 9 existing helios_md_compose tests still pass
- [x] All Plan 01-01 tests still pass (paths: frontmatter)
- [x] `cargo clippy -p helios-engine -- -D warnings` passes (0 errors)
- [x] No `.unwrap()` in new library code
- [x] Consolidated layer injected AFTER user, BEFORE project ancestors
- [x] `compose_with_memory` has `///` doc comment
- [x] Sync `compose()` unchanged

## Deviations from Plan

**1. [Rule 2 - REFACTOR folded into GREEN] Doc comment restructured for clippy compliance**
- **Found during:** GREEN clippy check
- **Issue:** `clippy::doc_lazy_continuation` and `clippy::doc_overindented_list_items` fired on the numbered list continuation in the doc comment for `compose_with_memory`
- **Fix:** Converted numbered list to bullet list (`- Layer N: ...`) which avoids continuation-indentation ambiguity under `-D warnings`
- **Files modified:** `crates/helios-engine/src/helios_md.rs`
- **Commit:** `df7d110` (folded into GREEN commit rather than separate REFACTOR)

## Known Stubs

None — `compose_with_memory()` is fully wired to `MemoryPort::recall()`.

## Threat Flags

No new network endpoints, auth paths, or trust boundaries introduced. The source filter `"source LIKE 'helios:consolidate/%'"` and `session_id` scoping address T-01-02-01 (tampering) and T-01-02-03 (cross-session leakage) per the plan's threat model. The 200 KiB truncation cap addresses T-01-02-02 (DoS via large consolidated facts).

## Self-Check: PASSED

- `crates/helios-engine/src/helios_md.rs` — exists, contains `compose_with_memory`
- `crates/helios-engine/tests/helios_md_compose.rs` — exists, contains `test_seven_layer_merge`
- RED commit `fef0db5` — verified in git log
- GREEN commit `df7d110` — verified in git log
- `cargo test -p helios-engine --test helios_md_compose`: 13 passed
- `cargo clippy -p helios-engine -- -D warnings`: 0 errors
