---
plan_id: 01-01
phase: 01-engine-completion
subsystem: engine
tags: [helios-md, frontmatter, glob, tdd]
dependency_graph:
  requires: []
  provides: [paths-frontmatter-gating]
  affects: [helios-md-compose]
tech_stack:
  added: []
  patterns: [manual-yaml-parsing, glob-conditional-gating]
key_files:
  created: []
  modified:
    - crates/helios-engine/src/helios_md.rs
    - crates/helios-engine/tests/helios_md_compose.rs
decisions:
  - Manual YAML parsing over serde_yaml to avoid new dependency
  - Block-style list parsing only (inline flow-style deferred)
  - Empty paths list treated as "no patterns" (file included unconditionally)
  - read_if_exists kept as raw IO; read_layer wraps it with frontmatter + glob logic
metrics:
  duration: 529s
  completed: "2026-04-25T01:51:42Z"
  tasks_completed: 1
  tasks_total: 1
  tests_added: 17
  files_changed: 2
---

# Phase 01 Plan 01: paths: frontmatter glob-conditional gating Summary

Manual YAML frontmatter parsing + glob-conditional gating for HELIOS.md hierarchy composer using the existing `glob` crate, no new dependencies added.

## Task Results

| Task | Name | Commit(s) | Status |
|------|------|-----------|--------|
| 1 | TDD -- paths: frontmatter glob-conditional gating | `89b832a` (RED), `324983a` (GREEN), `8b3e34a` (REFACTOR) | Done |

## What Was Built

Added `paths:` YAML frontmatter glob-conditional gating to the HELIOS.md hierarchy composer. When a HELIOS.md file contains YAML frontmatter (between `---` delimiters) with a `paths:` field listing glob patterns, the file is only included in the compose when at least one pattern matches a file in the current working directory. Files without frontmatter remain unconditionally included (backward compatible). Frontmatter is stripped from composed output.

### New Functions (all in `crates/helios-engine/src/helios_md.rs`)

- `parse_frontmatter(content) -> (Option<Vec<String>>, String)` -- extracts paths: glob patterns from YAML frontmatter, returns body without frontmatter delimiters
- `parse_paths_from_yaml(yaml) -> Option<Vec<String>>` -- manual block-style YAML list parser for `- "pattern"` entries
- `strip_quotes(s) -> String` -- removes surrounding single/double quotes from values
- `should_include(patterns, cwd) -> bool` -- evaluates glob patterns against cwd filesystem via `glob::glob`
- `read_layer(p, cwd) -> HeliosResult<Option<String>>` -- wraps read_if_exists + parse_frontmatter + should_include pipeline

### Updated Functions

- `HeliosMd::compose()` -- now calls `read_layer()` instead of `read_if_exists()` for all three layer categories (enterprise, user, project ancestors)

## Tests

| Category | Count | Status |
|----------|-------|--------|
| Existing unit tests (helios_md) | 7 | Pass |
| New unit tests (parse_frontmatter, parse_paths_from_yaml, strip_quotes, should_include) | 12 | Pass |
| Existing integration tests (helios_md_compose) | 4 | Pass |
| New integration tests (paths frontmatter) | 5 | Pass |
| **Total** | **28** | **All pass** |

### New Integration Tests

1. `test_paths_frontmatter_matching_glob_includes_file` -- matching glob pattern includes file
2. `test_paths_frontmatter_non_matching_glob_excludes_file` -- non-matching pattern excludes file
3. `test_no_frontmatter_always_included` -- backward compatibility regression guard
4. `test_paths_frontmatter_multiple_globs_any_match` -- any-match semantics with multiple patterns
5. `test_paths_frontmatter_strips_frontmatter_from_body` -- frontmatter delimiters stripped from output

## Decisions Made

1. **Manual YAML parsing over serde_yaml**: The plan explicitly required no serde_yaml dependency. Implemented a targeted parser for the `paths:` key with block-style `- "pattern"` list entries. Sufficient for the use case.
2. **Block-style only**: Inline flow-style (`paths: ["a", "b"]`) is not parsed. The plan specified block-style and this keeps the parser simple.
3. **Empty patterns = include**: If frontmatter has `paths:` with no list items, the file is included unconditionally. This avoids the surprising behavior of an empty list gating the file out.
4. **Separation of concerns**: Kept `read_if_exists` as raw IO and added `read_layer` as a wrapper. Cleaner, easier to test, smaller diff.

## Deviations from Plan

None -- plan executed exactly as written.

## TDD Gate Compliance

- RED gate (`test(...)`): `89b832a` -- 5 integration tests + 12 unit tests written first
- GREEN gate (`feat(...)`): `324983a` -- implementation passes all tests
- REFACTOR gate (`refactor(...)`): `8b3e34a` -- doc comments, cleanup

All three gates present in correct order in git log.

## Verification

```
cargo test -p helios-engine --test helios_md_compose  # 9 passed
cargo test -p helios-engine helios_md                  # 19 passed (101 filtered)
cargo clippy -p helios-engine -- -D warnings           # clean
cargo fmt --check -p helios-engine                     # clean
```

## Self-Check: PASSED

- [x] crates/helios-engine/src/helios_md.rs exists
- [x] crates/helios-engine/tests/helios_md_compose.rs exists
- [x] .planning/phases/01-engine-completion/01-01-SUMMARY.md exists
- [x] Commit 89b832a (RED) found
- [x] Commit 324983a (GREEN) found
- [x] Commit 8b3e34a (REFACTOR) found
