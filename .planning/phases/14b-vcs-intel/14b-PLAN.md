# Phase 14b: Full Artifact VCS + ProjectRepoIntel — Execution Plan

**Date**: 2026-04-29  
**Author**: Tin Dang  
**Status**: APPROVED FOR EXECUTION

---

## 0. Blueprint Ambiguity Resolution

### Resolved: Two separate repo surfaces, NOT unified

ADR-0002 is explicit: `.helios/artifacts/.git/` is a **Helios-owned artifact repo**, separate from the **user's project repo** at `<project>/.git/`. Helios never writes to the user's repo.

- **Tasks 1–3** target the **artifact repo** — branch ops, restore, per-hunk accept/reject, blame, log.
- **Task 4** targets the **user's project repo** in **read-only** mode (`ProjectRepoIntel`).
- "Staging area" from task spec is dropped — not meaningful in Helios's programmatic commit model.

### Resolved: Trait extension strategy

- `ArtifactStore` trait stays at 3 methods (scope guard: "additive only, no breaking changes"). Extended ops live as inherent methods on `GixArtifactStore` or as helper functions in sub-modules.
- `ProjectRepoIntel` is a **separate struct** in `helios-vcs/src/intel.rs`, not mixed into `ArtifactStore`.
- `ArtifactHistory` recipe in `helios-memory` is **not modified** (scope guard).

### Resolved: SC alignment (per ROADMAP §14b Success Criteria)

| SC | Requirement | Task |
|----|-------------|------|
| SC1 | `list_versions` joins gitoxide log with `ArtifactHistory` episode rows (semantic descriptions) | T5 join helper + IPC |
| SC2 | Read-only `ProjectRepoIntel` API over user `<project>/.git/` | T4 |
| SC3 | `DiffPlan` per-hunk accept/reject against gitoxide tree mutation | T2 |
| SC4 | ≥12 additional tests: ArtifactHistory join, read-only enforcement, branch ops, 100-version MVCC stress | T1 (100-version), T4 (read-only enforcement), T5 (join) |

### Resolved: gix feature flags

Current: `["max-performance-safe", "sha1", "tree-editor", "revision"]`

- Log/rev_walk: already works ✅
- Branch ref mutation: `gix::refs` via `repo.references()` / `edit_references()` — verify compile spike before T1 tests
- Status/dirty: `gix::status` feature needed; add to Cargo.toml features list
- Blame: Use rev-walk fallback (O(n×lines)) in Phase 14b; note `// TODO Phase 15: replace with gix::blame when stable`
- Read-only user repo: `ThreadSafeRepository::open_opts` with `isolated()` — already proven in `gix_store.rs`

---

## 1. Task Breakdown (7 tasks)

### Task 1: Branch ops + artifact log + 100-version stress

**Files to create**:
- `crates/helios-vcs/src/branch.rs` — `BranchInfo { name, is_head, commit_sha }`, inherent fns: `branch_list_sync`, `branch_create_sync`, `branch_delete_sync`
- `crates/helios-vcs/src/log.rs` — `CommitMeta { sha, message, author, timestamp_secs }`, `artifact_log_sync`

**Files to modify**:
- `crates/helios-vcs/src/lib.rs` — add `pub mod branch; pub mod log;` + re-exports
- `crates/helios-vcs/src/gix_store.rs` — add async wrapper methods `branches()`, `branch_create()`, `branch_delete()`, `artifact_log()`
- `crates/helios-vcs/Cargo.toml` — add `status` feature to gix if needed

**Tests**: 9 tests
1. `test_branch_list_returns_initial_ref` — empty repo (no commits): list is empty; after 1 commit on main, list returns main
2. `test_branch_create_creates_ref` — create "feature/x", appears in list
3. `test_branch_create_duplicate_errors` — create same name twice → error
4. `test_branch_delete_removes_ref` — delete after create
5. `test_branch_delete_nonexistent_errors` — error on missing branch
6. `test_artifact_log_empty_repo` — returns empty vec before first commit
7. `test_artifact_log_returns_commit_metas` — 3 commits, log returns 3 `CommitMeta` newest-first
8. `test_artifact_log_filter_by_artifact_id` — only commits touching artifact path returned
9. `test_commit_artifact_100_version_stress` — commit 100 versions, `list_versions().len() == 100`, read v50 bytes correct

**Confidence**: 0.80 (gix ref mutation API requires empirical validation; compile spike first)

---

### Task 2: Restore + per-hunk accept/reject (SC3)

**Files to create**:
- `crates/helios-vcs/src/restore.rs` — `restore_to_version(store, artifact_id, version) -> Result<Vec<u8>>`, `apply_accepted_hunks(store, artifact_id, base_version, plan, accepted_indices) -> Result<VersionRef>`

**Files to modify**:
- `crates/helios-vcs/src/lib.rs` — `pub mod restore;` + re-exports
- `crates/helios-vcs/src/gix_store.rs` — expose `read_blob_at_version` as `pub(crate)` or duplicate the logic behind a new public method

**Per-hunk accept/reject design**:
1. Read base content at `base_version` as UTF-8 lines
2. Apply hunks at `accepted_indices` using `similar` crate patch logic (already a dep)
3. Commit the merged content as a new artifact version
4. Return the new `VersionRef`

**Tests**: 7 tests
1. `test_restore_to_head_returns_latest_content` — commit, restore HEAD → same bytes
2. `test_restore_to_earlier_version` — commit v1, commit v2, restore v1 → v1 bytes
3. `test_restore_nonexistent_version_errors` — fake VersionRef → error
4. `test_restore_binary_content` — binary bytes round-trip
5. `test_apply_accepted_hunks_empty_selection` — no accepted hunks → content unchanged (new commit with same content)
6. `test_apply_accepted_hunks_single_hunk` — diff 2 versions, accept hunk 0 → result matches expected merge
7. `test_apply_accepted_hunks_all_hunks` — accepting all hunks = identical to `to` version content

**Confidence**: 0.88 (similar crate already used for diff; hunk reconstruction is mechanical)

---

### Task 3: Blame (simplified rev-walk)

**Files to create**:
- `crates/helios-vcs/src/blame.rs` — `BlameLine { line_no: usize, commit_sha: [u8; 20], author: String, timestamp_secs: i64, message: String }`, `blame_artifact_sync`

**Files to modify**:
- `crates/helios-vcs/src/lib.rs` — `pub mod blame;` + re-exports
- `crates/helios-vcs/src/gix_store.rs` — async wrapper `blame_artifact()`

**Implementation**: Rev-walk from HEAD, for each commit diff vs parent for the artifact path, track which lines were first introduced by which commit. O(n×lines) — documented as simplified implementation.

**Tests**: 6 tests
1. `test_blame_empty_repo` — no commits → empty blame
2. `test_blame_single_commit_all_lines_attributed` — all lines attributed to the sole commit
3. `test_blame_two_commits_split` — v1 adds 3 lines, v2 changes line 2 — line 2 attributed to v2
4. `test_blame_returns_correct_author` — synthetic "Helios Agent" author name in all blame lines
5. `test_blame_artifact_not_found_errors` — unknown artifact → VcsError::NotFound
6. `test_blame_line_count_matches_content` — blame returns one entry per content line

**Confidence**: 0.75 (rev-walk blame correctness verified by tests; perf not guaranteed but acceptable for Phase 14b)

---

### Task 4: ProjectRepoIntel — read-only user `.git/` scanner

**Files to create**:
- `crates/helios-vcs/src/intel.rs` — `ProjectRepoIntel`, `IntelScanner::scan(workspace_root) -> Result<ProjectRepoIntel>`

**Struct**:
```rust
pub struct ProjectRepoIntel {
    pub has_project_repo: bool,
    pub branch: Option<String>,
    pub head_sha: Option<String>,           // 40-hex or None if unborn HEAD
    pub is_dirty: bool,
    pub untracked_count: usize,
    pub recent_commits: Vec<CommitMeta>,    // newest-first, capped at 10
    pub language_histogram: BTreeMap<String, usize>,
    pub top_dirs: Vec<DirSummary>,
}

pub struct DirSummary {
    pub name: String,
    pub file_count: usize,
}
```

**Read-only enforcement**: Open with `Options::isolated().open_path_as_is(true)`. Never call any `write` method. Test enforces this by comparing `.git/` mtime before and after scan.

**Language histogram**: Walk workspace root, skip `.helios/`, `.git/`, `target/`, `node_modules/`, count file extensions. Capped at 1000 files.

**Dirty check**: If `gix::status` feature available, use it. Fallback: compare HEAD tree entry count vs index entry count (imprecise but safe read-only).

**Files to modify**:
- `crates/helios-vcs/src/lib.rs` — `pub mod intel;` + re-exports

**Tests**: 7 tests
1. `test_intel_no_git_repo` — workspace without `.git/` → `has_project_repo=false`, all other fields default
2. `test_intel_empty_repo_after_init` — freshly `gix::init`, branch=Some("main"?) or None, head_sha=None
3. `test_intel_with_one_commit` — head_sha is 40-hex, recent_commits.len()==1
4. `test_intel_language_histogram` — create `.rs` `.ts` files, histogram has correct counts
5. `test_intel_recent_commits_capped_at_10` — 15 commits → recent_commits.len()==10
6. `test_intel_top_dirs_lists_dirs` — workspace with src/, tests/ dirs → in top_dirs
7. `test_intel_read_only_enforcement` — snapshot `.git/COMMIT_EDITMSG` mtime before scan, assert unchanged after

**Confidence**: 0.85 (read-only ops proven in Phase 14a; dirty check has safe fallback)

---

### Task 5: SC1 version join helper + Tauri IPC + service

**Files to create**:
- `crates/helios-vcs/src/join.rs` — `EnrichedVersion { version_ref: VersionRef, description: Option<String>, lines_added: usize, lines_removed: usize }`, `enrich_versions(versions: &[VersionRef], episodes: &[Episode]) -> Vec<EnrichedVersion>` — pure function, matches by `metadata["version_ref"]` key
- `studio/src-tauri/src/services/repo_intel.rs` — `RepoIntelService { scanner, cache: RwLock<Option<(ProjectRepoIntelResponse, Instant)>> }`, TTL=60s
- `studio/src-tauri/src/ipc/repo_intel.rs` — IPC commands with specta::Type response types

**Files to modify**:
- `crates/helios-vcs/src/lib.rs` — `pub mod join;` + re-exports; add `helios-core` import for `Episode`
- `studio/src-tauri/src/services/mod.rs` — add `pub mod repo_intel;`
- `studio/src-tauri/src/ipc/mod.rs` — add `pub mod repo_intel;`
- `studio/src-tauri/src/app_state.rs` — add `repo_intel: Arc<RwLock<RepoIntelService>>`
- `studio/src-tauri/src/lib.rs` — register in `specta_builder()`
- `studio/src-tauri/Cargo.toml` — add `helios-vcs = { path = "../../crates/helios-vcs" }`

**IPC commands**:
```
vcs_branches(workspace_path: String) -> Result<Vec<BranchInfoResponse>, String>
vcs_artifact_log(workspace_path: String, artifact_id: String, limit: u32) -> Result<Vec<CommitMetaResponse>, String>
vcs_blame(workspace_path: String, artifact_id: String) -> Result<Vec<BlameLineResponse>, String>
vcs_restore(workspace_path: String, artifact_id: String, version_ref: String) -> Result<Vec<u8>, String>
repo_intel_get(workspace_path: String) -> Result<ProjectRepoIntelResponse, String>
```

**Note on `specta::Type` for `BTreeMap`**: Use `Vec<LanguageCount>` (struct with `ext: String, count: usize`) instead of raw `BTreeMap` in the IPC response to avoid specta compatibility risk.

**Tests**: 7 tests (pure service layer)
1. `test_enrich_versions_empty_episodes` — versions with no matching episodes → descriptions all None
2. `test_enrich_versions_matches_by_version_ref` — episode with `version_ref=<hex>@<ts>` → matched, description extracted
3. `test_repo_intel_service_cache_hit` — two calls within TTL → one scan
4. `test_repo_intel_service_cache_miss_after_ttl` — mock Instant advance → re-scan
5. `test_vcs_branches_ipc_helper` — temp repo with branch → returns BranchInfoResponse
6. `test_vcs_artifact_log_ipc_helper` — commit N times → log returns N entries
7. `test_repo_intel_no_git_repo_returns_no_repo` — workspace without `.git/` → `has_project_repo=false`

**Confidence**: 0.88

---

### Task 6: TypeScript bindings regeneration + frontend Repo Intel section

**Files to modify**:
- `studio/src-ui/src/components/sidebar/FileTreePanel.tsx` — add "Repo" section: branch badge, HEAD sha (7-char), dirty amber dot, recent-commits count
- `studio/src-ui/src/ipc/bindings.ts` — regenerated by `cargo test -p helios-studio`

**UI spec**: Extends existing panel, doesn't replace HELIOS.md editor. New "Repo" header (`GitBranch` icon, muted). Calls `repo_intel_get(currentProject.path)` on mount. Shows skeleton on load. State: `repoIntel: ProjectRepoIntelResponse | null`.

**Tests**: 4 component tests in `__tests__/FileTreePanel.test.tsx`
1. `test_shows_no_repo_when_has_project_repo_false` — shows "No git repo"
2. `test_shows_branch_name` — mock returns branch="main", badge shows "main"
3. `test_shows_dirty_indicator` — `is_dirty=true` → amber dot present
4. `test_shows_clean_when_not_dirty` — `is_dirty=false` → no amber dot

**Confidence**: 0.92

---

## 2. Dependency Graph

```
T1 (branch/log + 100-version stress)
  └── T2 (restore + per-hunk accept/reject) — reuses gix_store read internals
        └── T3 (blame) — reuses rev_walk from T1
              └── T4 (ProjectRepoIntel) — independent, user .git/ only
                    └── T5 (join helper + IPC + service) — unifies T1–T4
                          └── T6 (Frontend) — depends on T5 IPC bindings
```

Sequential execution: T1 → T2 → T3 → T4 → T5 → T6.

---

## 3. Test Count

| Task | Tests | Location |
|------|-------|----------|
| T1   | 9     | `helios-vcs::branch`, `helios-vcs::log`, `gix_store` stress |
| T2   | 7     | `helios-vcs::restore` |
| T3   | 6     | `helios-vcs::blame` |
| T4   | 7     | `helios-vcs::intel` |
| T5   | 7     | `helios-vcs::join`, `services::repo_intel`, `ipc::repo_intel` |
| T6   | 4     | `FileTreePanel.test.tsx` |
| **Total** | **40** | — |

ROADMAP SC4 requires ≥12 additional Rust tests in `helios-vcs`. Tasks 1–5 produce 36 Rust tests.

---

## 4. Commit Strategy

Each task = 1 atomic commit. Messages saved to `tmp/14b-t{N}.txt`.

Format:
```
feat(vcs): <summary> (Phase 14b T<N>)

<body with motivation and any API deviations>

author: Tin Dang
```

---

## 5. Pre-execution Spikes Required

Before writing any T1 tests:
1. **gix ref write spike**: 5-line test confirming `repo.references()` + `edit_references()` compiles against gix 0.83 for branch create/delete.
2. **gix status feature compile**: Add `status` to features list, run `cargo check -p helios-vcs`.

---

## 6. ROADMAP Update (post-T6)

Patch `.planning/ROADMAP.md` Phase 14b row:
```
| 14b. Full Artifact VCS + ProjectRepoIntel | ✅ Done | <T1–T6 commit SHAs> |
```
