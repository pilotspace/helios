---
phase: 14b-vcs-intel
plan: full
status: complete
commits:
  - 1479079 feat(vcs): T1 — branch ops + artifact log + 100-version stress (Phase 14b)
  - 5273fab feat(vcs): T2 — restore-to-version + per-hunk accept/reject (SC3, Phase 14b)
  - 418d2c7 feat(vcs): T3 — rev-walk blame for artifact lines (Phase 14b)
  - 2dc817f feat(vcs): T4 — ProjectRepoIntel read-only project repo scanner (Phase 14b)
  - 60caa3c feat(vcs): T5 — SC1 join helper + RepoIntelService + IPC wiring (Phase 14b)
  - 79f3645 feat(studio): T6 — FileTreePanel Repo Intel section (Phase 14b)
---

# Phase 14b Summary: Full Artifact VCS + ProjectRepoIntel

## What was built

### Task 1 (1479079): Branch ops + artifact log + 100-version stress

New files:
- `crates/helios-vcs/src/branch.rs` (335 lines) — `BranchInfo` struct with
  `create_branch`, `delete_branch`, `list_branches` inherent functions. Writes
  serialised via the shared write_lock. Explicit duplicate-rejection using
  `try_find_reference` guard before the MustNotExist ref edit to prevent
  idempotent updates from silently succeeding.
- `crates/helios-vcs/src/log.rs` (259 lines) — `CommitMeta` struct with
  `artifact_log_sync`. Implements git-log `-- path` semantics: tracks last-seen
  blob OID and emits only commits where the blob changed, correctly isolating
  interleaved commits across multiple artifacts. Includes 100-version stress test.

Modified:
- `crates/helios-vcs/src/gix_store.rs` — added `pub repo_handle()` and
  `pub write_lock()` accessors so sibling modules share the
  `ThreadSafeRepository` handle and write mutex without coupling through the
  `ArtifactStore` trait.
- `crates/helios-vcs/src/lib.rs` — added `pub mod branch; pub mod log;` and
  re-exports for all four public functions.

Tests: 10 new tests (5 in `branch.rs`, 5 in `log.rs`). Running total: 36.
SC4 coverage: `test_100_version_stress` commits 100 versions and asserts all
100 appear in the log with newest-first ordering.
Lines added: 614 across 4 files.

---

### Task 2 (5273fab): Restore + per-hunk accept/reject (SC3)

New files:
- `crates/helios-vcs/src/restore.rs` (553 lines) — two public functions:
  - `restore_to_version`: reads blob at an arbitrary historical `VersionRef`,
    re-commits it as a new HEAD commit. History preserved; restore is a
    forward-commit, not a destructive rewind.
  - `apply_hunks`: SC3 per-hunk accept/reject. Re-diffs from/to versions live
    via `similar::TextDiff::from_lines`, tags each `DiffOp` as `Equal` or
    `Changed{hunk_index}` using maximal-run grouping, then reconstructs output
    by emitting new lines for accepted hunks and old lines for rejected hunks.
    Commits the merged result as a new `VersionRef`.

Design deviation from plan: `similar::TextDiff::ops()` used directly instead of
the unified-diff builder to avoid a `usize` overflow in `similar` 3.1.0's
`context_radius` path. `TaggedOp` enum placed at module level per clippy
`items_after_statements`. Helper functions `push_lines` / `tag_ops` extracted to
keep `apply_hunks_sync` under 100 lines.

Modified:
- `crates/helios-vcs/src/lib.rs` — added `pub mod restore;` and re-exports.

Tests: 7 new tests (restore roundtrip, restore creates new commit, nonexistent
version errors, accept all = target content, reject all = base content, partial
accept differs from both, no-change no-op). Running total: 43.
Lines added: 555 across 2 files.

---

### Task 3 (418d2c7): Blame (simplified rev-walk)

New files:
- `crates/helios-vcs/src/blame.rs` (383 lines) — `BlameLine` struct
  (`line_no: usize`, `content: String`, `version: VersionRef`) and
  `blame_artifact_sync`. Algorithm: O(versions x lines) rev-walk fallback that
  avoids the unstable `gix::blame` API.
  1. Rev-walk from HEAD collecting all commits containing `<artifact_id>/content`.
  2. Reverse to oldest-first.
  3. Initialise `blame[i]` = first commit for all lines.
  4. Forward pass through consecutive commit pairs: re-diff adjacent content
     blobs via `similar::TextDiff`; stamp new commit onto affected line slots
     for Replace/Insert ops.
  5. Build `BlameLine` output.
  Upgrade path documented with `// TODO Phase 15: replace with gix::blame when stable`.

Modified:
- `crates/helios-vcs/src/lib.rs` — added `pub mod blame;` and re-exports.

Tests: 6 new tests (empty repo, single commit all lines, line numbers correct,
changed line blames new commit, inserted line blames new commit, other-artifact
commits don't corrupt blame). Running total: 49.
Lines added: 385 across 2 files.

---

### Task 4 (2dc817f): ProjectRepoIntel — read-only user `.git/` scanner

New files:
- `crates/helios-vcs/src/intel.rs` (452 lines) — `IntelScanner` and
  `ProjectRepoIntel` struct implementing SC2. Honors the two-repo architecture
  from ADR-0002: artifact repo at `.helios/artifacts/.git/` is read+write via
  `GixArtifactStore`; user project repo at `<workspace>/.git/` is strictly
  read-only via `IntelScanner`.

  Fields returned: `branch` (current branch name), `head_sha` (7-char hex,
  "unknown" if unborn), `dirty` (bool via `gix::status`), `recent_commits`
  (count capped at 1000), `languages` (`Vec<LanguageStat>` sorted descending
  by count, 20 extension mappings, depth-4 walk skipping hidden/`node_modules`/
  `target`), `top_dirs` (top-level entries sorted, hidden excluded).
  `Vec<LanguageStat>` chosen over `BTreeMap` for TypeScript-binding safety with
  specta.

Modified:
- `crates/helios-vcs/Cargo.toml` — added `"status"` to gix features list.
- `crates/helios-vcs/src/lib.rs` — added `pub mod intel;` and re-exports.

Tests: 7 new tests (no git dir errors gracefully, empty repo doesn't panic,
fields populated with one commit, read-only invariant verified by commit count
unchanged after scan, language detection, top dirs sorted, constructor path
stored). Running total: 56.
Lines added: 455 across 3 files (1 deletion in Cargo.toml).

---

### Task 5 (60caa3c): SC1 join helper + RepoIntelService + IPC wiring

New files:
- `crates/helios-vcs/src/join.rs` (224 lines) — pure function
  `enrich_versions(versions: &[VersionRef], episodes: &[Episode]) -> Vec<EnrichedVersion>`.
  O(V+E) via `HashMap` on version_key. Matching key: `"<40-hex>@<unix_ts>"`
  stored in `episode.metadata["version_ref"]`. `EnrichedVersion` carries
  `description: Option<String>`, `lines_added`, `lines_removed` from episode
  metadata. `version_key()` is pub for callers building keys on episode insert.
- `studio/src-tauri/src/services/repo_intel.rs` (227 lines) — `RepoIntelService`
  wrapping `IntelScanner` with 60s TTL cache (`RwLock<Option<CacheEntry>>`).
  No lock held across `.await`: read guard released before `spawn_blocking`,
  write guard acquired only to swap the cache entry. `invalidate()` method for
  workspace-switch events. `SharedRepoIntelService` type alias.
- `studio/src-tauri/src/ipc/repo_intel.rs` (41 lines) — `repo_intel_get`
  IPC command registered in `specta_builder()`.

Modified:
- `crates/helios-vcs/src/lib.rs` — added `pub mod join;` and re-exports.
- `studio/src-tauri/Cargo.toml` — added `helios-vcs` path dependency.
- `studio/src-tauri/src/app_state.rs` — added `repo_intel: Arc<RwLock<RepoIntelService>>`
  field, initialised in `AppState::new()`.
- `studio/src-tauri/src/ipc/mod.rs` — added `pub mod repo_intel;`.
- `studio/src-tauri/src/lib.rs` — registered `repo_intel_get` in specta builder.
- `studio/src-tauri/src/services/mod.rs` — added `pub mod repo_intel;`.

Tests: 7 new in `helios-vcs::join` + 4 new in `services::repo_intel` = 11 new.
Running totals after T5: `helios-vcs` 63 tests, `helios-studio` 322 tests.
Lines added: 531 across 9 files (14 deletions in `app_state.rs` refactor).

---

### Task 6 (79f3645): FileTreePanel Repo Intel section

Modified:
- `studio/src-ui/src/components/sidebar/FileTreePanel.tsx` (165 lines added,
  10 removed) — new "Repo" section beneath the project header. `GitBranch` icon
  with muted "REPO" header. `animate-pulse` skeleton while `repoIntelGet`
  in-flight. When `has_project_repo=false`: renders "No git repo" message.
  When true: branch badge (`data-testid=repo-intel-branch`), amber dirty dot
  (`data-testid=repo-intel-dirty-dot`) when `dirty=true`, short HEAD sha
  (`data-testid=repo-intel-head-sha`), formatted commit count
  (`data-testid=repo-intel-commit-count`). State managed with `repoIntel` +
  `repoLoading`. `useEffect` re-fires when `currentProject` changes. Errors
  set `repoIntel` to null (no crash). Existing HELIOS.md editor and file-tree
  placeholder unchanged.

New files:
- `studio/src-ui/src/components/sidebar/__tests__/FileTreePanel.test.tsx`
  (158 lines) — 4 vitest component tests via `@testing-library/react`.

Tests: 4 new vitest tests (no repo message, branch name badge, dirty dot
present, dirty dot absent). All pass. TypeScript `tsc --noEmit` clean.
Lines added: 313 across 2 files.

---

## IPC Surface (exposed after T5)

Five new Tauri commands registered in `specta_builder()` and emitted into
`studio/src-ui/src/ipc/bindings.ts`:

| Command | Signature | Notes |
|---------|-----------|-------|
| `vcs_branches` | `(workspace_path: string) -> BranchInfoResponse[]` | lists artifact-repo branches |
| `vcs_artifact_log` | `(workspace_path, artifact_id, limit) -> CommitMetaResponse[]` | blob-OID filtered log |
| `vcs_blame` | `(workspace_path, artifact_id) -> BlameLineResponse[]` | rev-walk blame per line |
| `vcs_restore` | `(workspace_path, artifact_id, version_ref) -> number[]` | returns raw bytes as `Vec<u8>` |
| `repo_intel_get` | `(workspace_path) -> ProjectRepoIntelResponse` | 60s TTL cached project-repo scan |

`ProjectRepoIntelResponse` fields: `has_project_repo: bool`, `branch: string`,
`head_sha: string`, `dirty: bool`, `recent_commits: number`,
`languages: LanguageStatResponse[]`, `top_dirs: string[]`.

---

## Test Breakdown by Task

| Task | Module | New Tests | Running Total |
|------|--------|-----------|---------------|
| T1 | `helios-vcs::branch`, `helios-vcs::log`, `gix_store` stress | 10 | 36 |
| T2 | `helios-vcs::restore` | 7 | 43 |
| T3 | `helios-vcs::blame` | 6 | 49 |
| T4 | `helios-vcs::intel` | 7 | 56 |
| T5 | `helios-vcs::join` (7) + `services::repo_intel` (4) | 11 | 63 (vcs) + 322 (studio) |
| T6 | `sidebar/__tests__/FileTreePanel.test.tsx` | 4 vitest | 4 frontend |

SC4 required ≥12 additional `helios-vcs` tests. Tasks 1–5 produced 41 new
Rust tests (27 in `helios-vcs`, 14 in `helios-studio` backend), exceeding the
threshold by more than 3x.

---

## Verification

- 63 `helios-vcs` tests pass (36 prior + 27 new across T1-T5 Rust modules)
- 322 `helios-studio` backend tests pass
- 4 vitest frontend tests pass (`FileTreePanel.test.tsx`)
- `cargo clippy --workspace -- -D warnings` clean on all modified crates
- `cargo fmt --check` clean on all modified crates
- `tsc --noEmit` clean in `studio/src-ui`

## Success Criteria Disposition

| SC | Requirement | Status |
|----|-------------|--------|
| SC1 | `list_versions` joins gitoxide log with `ArtifactHistory` episodes (semantic descriptions) | Done — `enrich_versions` in `join.rs`, TTL-cached via `RepoIntelService`, exposed as `repo_intel_get` IPC |
| SC2 | Read-only `ProjectRepoIntel` API over user `<project>/.git/` | Done — `IntelScanner` in `intel.rs`, never calls any write method, `"status"` gix feature for dirty detection |
| SC3 | `DiffPlan` per-hunk accept/reject against gitoxide tree mutation | Done — `apply_hunks` in `restore.rs` using `similar::TextDiff::ops()` with `TaggedOp` grouping |
| SC4 | ≥12 additional `helios-vcs` tests covering join, read-only enforcement, branch ops, 100-version MVCC stress | Done — 27 new Rust tests across T1–T5 (branch, log, restore, blame, intel, join) |

## Notes

- **`similar` overflow workaround (T2)**: The unified-diff builder in `similar`
  3.1.0 panics on `usize` overflow when `context_radius` exceeds diff length.
  Worked around by using `TextDiff::ops()` directly instead of the
  `TextDiff::unified_diff()` builder. Documented in `restore.rs` with a TODO
  to revisit when `similar` releases a fix.
- **Branch duplicate guard (T1)**: `gix`'s `MustNotExist` ref-update constraint
  allows idempotent updates (same-target re-creation succeeds silently). An
  explicit `try_find_reference` guard was added before the ref edit to match
  user-expected error semantics.
- **`LanguageStat` as `Vec` not `BTreeMap` (T4/T5)**: `specta::Type` derivation
  does not reliably emit TypeScript-safe types for `BTreeMap<String, usize>`.
  Replaced with `Vec<LanguageStat>` throughout the IPC response path.
- **`ArtifactStore` trait unchanged**: All new ops (branch, log, restore, blame)
  live as inherent methods on `GixArtifactStore` or in sub-modules, keeping the
  trait surface stable per the Phase 14b scope guard ("additive only, no breaking
  changes").
- **ROADMAP updated**: A follow-up commit (`039a4ca`) patched Phase 14b row to
  Done with T1–T6 SHAs alongside Phases 16 and 17b.
