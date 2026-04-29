# Phase 14a: Workspace Scaffold + Minimal Artifact VCS

**Status:** PLANNED
**Target rung:** v1.0-alpha
**Date:** 2026-04-29
**Author:** Tin Dang
**Requirements:** WS-01, WS-02, WS-03, WS-04, WS-05, WS-06, WS-07, WS-08, VCS-01, VCS-02
**Depends on:** Phase 1 (engine loop, ENG-08 HELIOS.md hierarchy — shipped), Phase 2 (AppState scaffolding — shipped)
**Sources:** ADR-0002 (gitoxide artifact MVCC), ADR-0001 (embedded engine), blueprint §4 (Workspace Model), blueprint §9 (Artifact System — alpha subset), ROADMAP Phase 14a, REQUIREMENTS WS-01..WS-08 + VCS-01 + VCS-02

---

## 1. Phase Overview

Phase 14a delivers three things:

1. **`crates/helios-vcs/`** — a new crate wrapping gitoxide (`gix`) with a minimal 3-method `ArtifactStore` trait (+ constructor) for byte-level artifact versioning in a dedicated `.helios/artifacts/.git/` repo, isolated from the user's project `.git/`.

2. **WorkspaceService** in `studio/src-tauri/` — scaffolds `.helios/` on first use, manages `~/.helios/recents.json`, reads `settings.toml`, wires `HELIOS.md` into the existing 7-layer hierarchy composer (ENG-08 already shipped).

3. **UI: ProjectPicker dialog + sidebar toggle** — Studio launches into an Open-Project dialog (Open / Create / Recents); left sidebar toggles between Agent panel and File-tree panel; toggle state persists per-project.

### What is NOT in 14a (deferred to 14b)

- `ArtifactHistory` recipe join on `list_versions` (requires 17b recipes)
- `ProjectRepoIntel` read-only API over user `.git/`
- Replacing `InMemoryArtifactStore` in helios-tools-artifact — the existing ArtifactPort stays as-is; helios-vcs ships as a lower-level primitive alongside it
- Branch operations on the artifact repo
- Full DiffPlan with structured per-hunk accept/reject wired to the UI

### Scope clarification: two distinct traits

| Trait | Crate | Level | Purpose |
|-------|-------|-------|---------|
| `ArtifactPort` | `helios-tools-artifact` | Domain (SessionId, ArtifactKind, title, content strings) | Existing tool CRUD contract; InMemoryArtifactStore backs it today |
| `ArtifactStore` | `helios-vcs` | Byte-level (artifact_id, raw bytes, commit oid) | New gitoxide-backed storage primitive |

In 14a these coexist. 14b bridges them: `ArtifactPort` implementations delegate writes to `ArtifactStore` so all artifact mutations flow through gitoxide.

---

## 2. Crate Design: `helios-vcs`

### 2.1 `ArtifactStore` trait (3 methods)

`open()` is an inherent constructor on the implementation struct, not a trait method — it is repo-specific (gitoxide). The trait exposes the 3 storage operations.

```rust
// crates/helios-vcs/src/store.rs

use async_trait::async_trait;
use helios_core::error::HeliosResult;

use crate::types::{DiffPlan, VersionRef};

/// Byte-level artifact versioning contract.
///
/// Implementations are `Send + Sync + 'static` for use behind `Arc`.
/// All methods are async to accommodate spawn_blocking wrappers around
/// synchronous git operations.
#[async_trait]
pub trait ArtifactStore: Send + Sync + 'static {
    /// Commit a new version of an artifact.
    ///
    /// `artifact_id` scopes the commit to a path within the repo.
    /// `content` is the raw bytes of the artifact.
    /// Returns a `VersionRef` (gitoxide commit oid) for the new version.
    async fn commit_artifact(
        &self,
        artifact_id: &str,
        content: &[u8],
        message: &str,
    ) -> HeliosResult<VersionRef>;

    /// List all versions of an artifact, ordered newest-first.
    async fn list_versions(
        &self,
        artifact_id: &str,
    ) -> HeliosResult<Vec<VersionRef>>;

    /// Compute a line-level diff between two versions of an artifact.
    async fn diff(
        &self,
        artifact_id: &str,
        from: VersionRef,
        to: VersionRef,
    ) -> HeliosResult<DiffPlan>;
}
```

### 2.2 `GixArtifactStore` implementation struct

```rust
// crates/helios-vcs/src/gix_store.rs

use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Mutex;

/// gitoxide-backed artifact store.
///
/// Wraps a `gix::Repository` at `<project>/.helios/artifacts/.git/`.
/// All gix operations are synchronous; they run inside `spawn_blocking`.
/// Concurrent writes are serialized via `Mutex<gix::Repository>`.
pub struct GixArtifactStore {
    workspace: PathBuf,
    repo: Arc<Mutex<gix::Repository>>,
}

impl GixArtifactStore {
    /// Open (or init) the artifact repo at `<workspace>/.helios/artifacts/`.
    ///
    /// If `.helios/artifacts/.git/` does not exist, initializes a new repo.
    /// Uses `gix::open_opts` with path-as-is to prevent walking up to the
    /// user's project repo.
    pub async fn open(workspace: PathBuf) -> HeliosResult<Self> { /* ... */ }
}
```

**Key implementation details:**

- `gix::Repository` is `Send` but `gix::Object<'_>` is not — all borrows stay local within the `spawn_blocking` closure.
- Concurrent writes serialized via `Arc<Mutex<gix::Repository>>` — the Mutex is released across the `spawn_blocking` boundary (lock acquired inside the blocking closure, not held across `.await`).
- Commits use a synthetic author: `Helios Agent <helios@localhost>` (configurable via `settings.toml`).
- `gix::open_opts` with `Options::open_path_as_is(true)` prevents discovery walking up to the user's `.git/`.

### 2.3 `VersionRef` type

```rust
// crates/helios-vcs/src/types.rs

/// A reference to a specific artifact version backed by a gitoxide commit oid.
///
/// Per ADR-0002, this leaks through the ArtifactStore API. Switching backends
/// later requires a one-way migration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VersionRef {
    /// The raw 20-byte SHA-1 object id from gitoxide.
    pub oid: [u8; 20],
    /// Wall-clock timestamp of the commit (Unix seconds).
    pub timestamp: i64,
}
```

### 2.4 `DiffPlan` type

```rust
// crates/helios-vcs/src/types.rs

/// Line-level diff between two artifact versions.
///
/// Alpha ships line-based diff only. AST-aware mode wraps this in Phase 15.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffPlan {
    pub from: VersionRef,
    pub to: VersionRef,
    pub hunks: Vec<DiffHunk>,
    /// Total lines added across all hunks.
    pub lines_added: usize,
    /// Total lines removed across all hunks.
    pub lines_removed: usize,
}

/// A contiguous region of changed lines.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffHunk {
    pub old_start: usize,
    pub old_lines: usize,
    pub new_start: usize,
    pub new_lines: usize,
    /// The textual content of the hunk in unified-diff format.
    pub content: String,
}
```

### 2.5 Crate manifest sketch

```toml
[package]
name = "helios-vcs"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
license.workspace = true

[dependencies]
async-trait = { workspace = true }
gix = { version = "0.83", default-features = false, features = ["max-performance-safe"] }
helios-core = { path = "../helios-core" }
serde = { workspace = true }
serde_json = { workspace = true }
thiserror = { workspace = true }
tokio = { workspace = true }
tracing = { workspace = true }

[dev-dependencies]
tempfile = { workspace = true }
tokio = { workspace = true, features = ["test-util"] }
```

> **Note:** ROADMAP claims "gix v0.83 spike confirmed 3-method surface viable in alpha." The exact version will be resolved via `cargo add gix` at implementation time — verify v0.83+ exists on crates.io; if not, use latest stable and update the ROADMAP. Feature set `max-performance-safe` is a starting point for local-only ops; spike minimal features during Task 1 and trim further if compile time is excessive.

---

## 3. Task Breakdown

Eight tasks, each independently committable. TDD: write failing tests first, then implement.

### Wave structure (parallelism)

```
Wave 1: Task 1 (helios-vcs scaffold)
Wave 2: Task 2 (gix backend) + Task 4 (WorkspaceService) — independent
Wave 3: Task 3 (diff) — depends on Task 2
Wave 4: Task 5 (IPC commands) — depends on Task 2 + Task 4
Wave 5: Task 6 (ProjectPicker UI) + Task 7 (sidebar toggle) — independent, can mock IPC
Wave 6: Task 8 (integration wiring + e2e)
```

---

### Task 1: `helios-vcs` crate scaffold + `ArtifactStore` trait + `VersionRef` type

**Goal:** Empty crate compiles, trait is defined, types exist, workspace member registered.

**Files created:**
- `crates/helios-vcs/Cargo.toml`
- `crates/helios-vcs/src/lib.rs` — `#![forbid(unsafe_code)]`, `#![warn(missing_docs)]`, module declarations
- `crates/helios-vcs/src/store.rs` — `ArtifactStore` trait
- `crates/helios-vcs/src/types.rs` — `VersionRef`, `DiffPlan`, `DiffHunk`
- `crates/helios-vcs/src/error.rs` — `VcsError` enum via thiserror
- `Cargo.toml` (workspace) — add `crates/helios-vcs` to members

**Tests (TDD, ≥ 8):**
1. `test_version_ref_display_roundtrip` — Display + FromStr for VersionRef
2. `test_version_ref_serde_roundtrip` — serialize/deserialize JSON
3. `test_version_ref_eq_by_oid` — equality is oid-based
4. `test_diff_plan_empty_hunks` — DiffPlan with zero hunks is valid
5. `test_diff_hunk_serde` — DiffHunk round-trips through JSON
6. `test_vcs_error_display` — VcsError variants have meaningful messages
7. `test_version_ref_default_is_zero_oid` — if Default is implemented
8. `test_artifact_store_trait_is_object_safe` — `Box<dyn ArtifactStore>` compiles (trybuild or direct)

**Commit scope:** `feat(vcs): scaffold helios-vcs crate with ArtifactStore trait and VersionRef type`

---

### Task 2: gitoxide backend — open/init, commit_artifact, list_versions

**Goal:** `GixArtifactStore` opens (or inits) a gitoxide repo, commits artifact bytes, lists versions.

**Files created/modified:**
- `crates/helios-vcs/src/gix_store.rs` — `GixArtifactStore` struct + `ArtifactStore` impl
- `crates/helios-vcs/src/lib.rs` — add `gix_store` module, re-export `GixArtifactStore`
- `crates/helios-vcs/Cargo.toml` — add `gix` dependency

**Implementation details:**
- `open()` → `gix::init()` if no `.git/` exists, else `gix::open_opts()` with `open_path_as_is(true)`
- `commit_artifact()` → create blob, update tree entry at `<artifact_id>/content`, create commit with synthetic author, return `VersionRef` from commit oid
- `list_versions()` → walk commit log filtering for commits that touched `<artifact_id>/content`, collect into `Vec<VersionRef>` newest-first
- All gix calls wrapped in `tokio::task::spawn_blocking`
- `Arc<Mutex<gix::Repository>>` for write serialization; lock acquired inside `spawn_blocking` closure

**Tests (TDD, ≥ 10):**
1. `test_open_creates_repo_if_missing` — temp dir, open, verify `.git/` exists
2. `test_open_idempotent` — open twice on same dir, no error
3. `test_commit_artifact_returns_version_ref` — commit bytes, get VersionRef with non-zero oid
4. `test_commit_artifact_content_roundtrip` — commit then read back blob, bytes match
5. `test_list_versions_empty_artifact` — unknown artifact_id returns empty vec
6. `test_list_versions_ordering` — commit 3 versions, list returns newest-first
7. `test_list_versions_counts_match` — commit N times, list returns exactly N entries
8. `test_commit_uses_synthetic_author` — verify commit signature contains "Helios Agent"
9. `test_artifact_repo_isolation` — create user `.git/` in parent dir, verify gix_store never opens it
10. `test_concurrent_commits_do_not_corrupt` — spawn 10 concurrent commit_artifact calls, all succeed, list_versions returns 10

**Commit scope:** `feat(vcs): gitoxide backend — open/init, commit_artifact, list_versions`

---

### Task 3: diff implementation (blob diff → DiffPlan)

**Goal:** `GixArtifactStore::diff()` computes a line-level diff between two committed versions.

**Files modified:**
- `crates/helios-vcs/src/gix_store.rs` — implement `diff()` method
- `crates/helios-vcs/src/diff.rs` — line-level diff algorithm (either via `gix-diff` or `similar` crate)

**Implementation details:**
- Retrieve blob content for both VersionRefs from the gix repo
- Compute line-level diff using `similar` crate (Myers algorithm) — lighter dependency than full `gix-diff`
- Map diff ops to `Vec<DiffHunk>` with line ranges and unified-diff content
- Count `lines_added` / `lines_removed` across all hunks

**Tests (TDD, ≥ 8):**
1. `test_diff_identical_versions` — same content, zero hunks
2. `test_diff_single_line_add` — add one line, one hunk with 1 line added
3. `test_diff_single_line_remove` — remove one line, one hunk with 1 line removed
4. `test_diff_multi_hunk` — changes in separate regions produce multiple hunks
5. `test_diff_complete_rewrite` — entirely different content, one large hunk
6. `test_diff_empty_to_content` — first version empty, second has content
7. `test_diff_content_to_empty` — first has content, second is empty
8. `test_diff_invalid_version_ref_errors` — non-existent oid returns VcsError

**Commit scope:** `feat(vcs): line-level diff via similar crate`

---

### Task 4: WorkspaceService in studio/src-tauri

**Goal:** Scaffold `.helios/` directory tree, manage recents, read settings.toml, wire HELIOS.md.

**Files created/modified:**
- `studio/src-tauri/src/services/workspace.rs` — `WorkspaceService` struct
- `studio/src-tauri/src/services/mod.rs` — add `workspace` module

**WorkspaceService responsibilities:**
- `scaffold(project_path)` → create full `.helios/` subtree if missing (idempotent)
- `read_settings(project_path)` → parse `<project>/.helios/settings.toml`
- `write_local_settings(project_path, key, value)` → update `.local.toml`
- `load_helios_md(project_path)` → read `<project>/.helios/HELIOS.md` for 7-layer composer
- `create_scratch()` → auto-create `~/Documents/Helios/scratch/<YYYY-MM-DD-HHMM>/` (local time, matches user expectations)
- `write_helios_md(project_path, content)` → write updated HELIOS.md content (user edits from UI)
- `read_local_setting(project_path, key)` / `write_local_setting(project_path, key, value)` → read/write `.helios/.local.toml` keys (machine-local, gitignored)
- `add_recent(path)` / `list_recents()` / `remove_recent(path)` / `pin_recent(path)` / `unpin_recent(path)` → manage `~/.helios/recents.json`

**Scaffold subtree (from blueprint §4):**
```
.helios/
├── settings.toml
├── .local.toml
├── HELIOS.md
├── sessions/
├── scratchpads/
├── memory/
├── skills/
├── commands/
├── agents/
├── hooks/
├── plugins/
├── output-styles/
├── artifacts/
├── mcp/
└── .cache/
```

**Shipped `.gitignore` inside `.helios/` (verbatim from blueprint §4):**
```
.local.toml
sessions/*.events.jsonl
memory/recall.cache.bin
artifacts/.git/
.cache/
```

**Layering note:** `WorkspaceService` is filesystem-tier. The existing `ProjectService` (in-memory CRUD with id/name/status) stays as-is. WorkspaceService manages the on-disk scaffold; ProjectService manages the in-memory project list. Task 5 bridges them.

**Tests (TDD, ≥ 10):**
1. `test_scaffold_creates_full_subtree` — verify all 15 directories + 3 files exist after scaffold
2. `test_scaffold_idempotent` — scaffold twice, no error, no data loss
3. `test_scaffold_preserves_existing_helios_md` — pre-existing HELIOS.md not overwritten
4. `test_scaffold_writes_gitignore` — `.helios/.gitignore` contains all 5 exclusion patterns
5. `test_scaffold_creates_default_settings_toml` — valid TOML with expected defaults
6. `test_create_scratch_dir` — creates `~/Documents/Helios/scratch/<timestamp>/` with `.helios/`
7. `test_recents_add_and_list` — add 3 paths, list returns all 3 sorted by most-recent
8. `test_recents_remove` — add then remove, list excludes removed
9. `test_recents_pin_unpin` — pinned items sort to top
10. `test_recents_persists_to_disk` — write recents, create new WorkspaceService, read back
11. `test_read_settings_toml` — scaffold then read, returns expected defaults
12. `test_load_helios_md_returns_content` — scaffold, write custom HELIOS.md, read back matches

**Commit scope:** `feat(studio): WorkspaceService — scaffold .helios/, recents, settings.toml`

---

### Task 5: IPC commands — project_open, project_create_workspace, project_list_recents

**Goal:** Frontend can open a project folder, create a workspace, and list recent projects via Tauri IPC.

**Files created/modified:**
- `studio/src-tauri/src/ipc/workspace.rs` — new IPC command module
- `studio/src-tauri/src/ipc/mod.rs` — add workspace module
- `studio/src-tauri/src/lib.rs` — register new commands in `.invoke_handler()`
- `studio/src-tauri/src/app_state.rs` — add `WorkspaceService` to AppState

**IPC commands:**
1. `project_open(path: String)` → scaffold if needed, read settings, add to recents, return `ProjectInfo`
2. `project_create_workspace(parent_dir: String, name: String)` → create dir + scaffold, add to recents, return `ProjectInfo`
3. `project_create_scratch()` → auto-create scratch dir, scaffold, add to recents, return `ProjectInfo`
4. `project_list_recents()` → return `Vec<RecentProject>` with path, name, pinned, last_opened
5. `project_pin_recent(path: String)` / `project_unpin_recent(path: String)` — toggle pin
6. `project_remove_recent(path: String)` — remove from recents list
7. `project_read_helios_md(path: String)` → return HELIOS.md content as String
8. `project_write_helios_md(path: String, content: String)` → write updated HELIOS.md (user edits from UI)
9. `project_read_local_setting(path: String, key: String)` → read a key from `.helios/.local.toml`
10. `project_write_local_setting(path: String, key: String, value: String)` → write a key to `.helios/.local.toml`

**Path safety:** All paths are canonicalized via `std::fs::canonicalize()`. Reject paths containing `..` after canonicalization. Reject symlinks to system directories. The folder-picker uses `tauri-plugin-dialog` (already registered in SHL-01) — no custom file picker code.

**Tests (TDD, ≥ 8):**
1. `test_project_open_scaffolds_and_returns_info` — open non-helios dir, verify scaffold + response
2. `test_project_open_existing_helios_dir` — open already-scaffolded dir, no double-scaffold
3. `test_project_create_workspace` — create new project, verify folder + scaffold exist
4. `test_project_create_scratch` — creates timestamped dir under ~/Documents/Helios/scratch/
5. `test_project_list_recents_empty` — fresh state returns empty
6. `test_project_list_recents_ordered` — open 3 projects, recents ordered by most-recent
7. `test_project_pin_unpin` — pin sorts to top, unpin removes pin
8. `test_project_open_rejects_invalid_path` — non-existent path returns error

**Commit scope:** `feat(studio): workspace IPC commands — open, create, scratch, recents`

---

### Task 6: ProjectPicker dialog UI component

**Goal:** On Studio launch (before chat surface), user sees a modal dialog with Open / Create / Recents.

**Files created/modified:**
- `studio/src-ui/src/components/project/ProjectPicker.tsx` — main dialog component
- `studio/src-ui/src/components/project/RecentsList.tsx` — recent projects list with pin/remove
- `studio/src-ui/src/components/project/index.ts` — barrel export
- `studio/src-ui/src/stores/project-store.ts` — Zustand store for current project + recents
- `studio/src-ui/src/components/layout/Shell.tsx` — conditional render: ProjectPicker if no project, Shell if project open

**UI-SPEC note:** The UI-SPEC does not yet have a `ProjectPicker` composite or `WF-1` (open project flow). This plan inlines the component contract. A UI-SPEC update should follow as a documentation task.

**Component contract — `ProjectPicker`:**
- Full-screen modal (centered card, 520px wide, warm-dark surface)
- Three sections:
  1. **Open Folder** — button triggers `tauri-plugin-dialog` folder picker → calls `project_open` IPC
  2. **Create New** — inline form: parent dir (folder picker) + project name text input → calls `project_create_workspace` IPC
  3. **Recent Projects** — virtualized list from `project_list_recents` IPC; each row: folder icon + name + path + last-opened relative time; hover reveals pin/unpin + remove; click opens
- "Scratch" button at bottom — calls `project_create_scratch` IPC
- Escape does nothing (project required before chat)
- Keyboard: Tab cycles sections, Enter confirms, arrow keys navigate recents

**Tests (TDD, ≥ 8):**
1. `test_project_picker_renders_three_sections` — Open, Create, Recents visible
2. `test_project_picker_open_calls_dialog` — click Open triggers folder picker
3. `test_project_picker_create_validates_name` — empty name shows error
4. `test_project_picker_recents_renders_list` — mock recents, verify rows
5. `test_project_picker_recents_click_opens` — click recent calls project_open
6. `test_project_picker_recents_pin_toggle` — pin icon toggles
7. `test_project_picker_scratch_button` — click Scratch calls project_create_scratch
8. `test_project_picker_escape_noop` — Escape key does not dismiss (project required)

**Commit scope:** `feat(studio): ProjectPicker dialog — open, create, recents, scratch`

---

### Task 7: Sidebar toggle (Agent panel ↔ File-tree panel)

**Goal:** Left sidebar has a segmented toggle switching between Agent panel (sessions/agents/todos) and File-tree panel (project files). Toggle state persists per-project in `.helios/.local.toml`.

**Files created/modified:**
- `studio/src-ui/src/components/sidebar/SidebarToggle.tsx` — segmented toggle component
- `studio/src-ui/src/components/sidebar/FileTreePanel.tsx` — file-tree placeholder (real tree in 14b)
- `studio/src-ui/src/components/sidebar/index.ts` — update exports
- `studio/src-ui/src/components/layout/Sidebar.tsx` — integrate toggle, conditional render
- `studio/src-ui/src/stores/project-store.ts` — add `sidebarMode: 'agent' | 'files'` with persistence

**Behavior:**
- Toggle renders as two icon buttons (Agent icon / Files icon) at the top of the sidebar, below the header
- Agent panel = existing sidebar content (sessions, search, etc.)
- File-tree panel = placeholder in 14a (reads project directory tree, renders as nested list); real implementation lands incrementally
- File-tree panel header includes an "Edit HELIOS.md" button that opens a textarea/Monaco editor on `<project>/.helios/HELIOS.md` via `project_read_helios_md` / `project_write_helios_md` IPC (SC#3: "editable from the UI")
- Toggle state persisted to `.helios/.local.toml` via `project_write_local_setting` IPC (Task 5, command #10) (machine-local, gitignored per blueprint §4)
- Keyboard shortcut: `Cmd+Shift+E` toggles (VS Code convention)

**Tests (TDD, ≥ 8):**
1. `test_sidebar_toggle_renders_two_options` — Agent and Files buttons visible
2. `test_sidebar_toggle_default_agent` — default panel is Agent
3. `test_sidebar_toggle_switches_to_files` — click Files, panel content changes
4. `test_sidebar_toggle_switches_back_to_agent` — click Agent, sessions list returns
5. `test_sidebar_toggle_keyboard_shortcut` — Cmd+Shift+E toggles
6. `test_sidebar_toggle_persists_state` — toggle to Files, verify store updated
7. `test_file_tree_panel_renders_placeholder` — File-tree panel shows project path
8. `test_sidebar_toggle_collapsed_state` — toggle works when sidebar is collapsed to icon rail
9. `test_file_tree_panel_edit_helios_md_button` — "Edit HELIOS.md" button visible in File-tree header
10. `test_helios_md_editor_loads_content` — clicking edit button loads HELIOS.md content into editor

**Commit scope:** `feat(studio): sidebar toggle — Agent panel ↔ File-tree panel with per-project persistence`

---

### Task 8: Integration wiring + e2e test

**Goal:** End-to-end flow works: launch → ProjectPicker → open folder → scaffold → sidebar toggle → helios-vcs opens artifact repo → commit artifact → list versions → diff.

**Files modified:**
- `studio/src-tauri/src/app_state.rs` — wire `GixArtifactStore` initialization on project open
- `studio/src-tauri/src/ipc/workspace.rs` — project_open initializes `GixArtifactStore` and stores in AppState
- Integration test file (new)

**Tests (TDD, ≥ 8):**
1. `test_e2e_scaffold_and_open_artifact_store` — scaffold .helios/, open GixArtifactStore, verify ready
2. `test_e2e_commit_and_list_through_ipc` — project_open → commit artifact → list versions via store
3. `test_e2e_diff_through_ipc` — commit two versions → diff returns hunks
4. `test_e2e_helios_md_loaded_on_project_open` — HELIOS.md content available after open
5. `test_e2e_artifact_repo_isolation` — user `.git/` exists, artifact store only uses `.helios/artifacts/.git/`
6. `test_e2e_scratch_workspace_auto_create` — create_scratch → full scaffold + artifact store ready
7. `test_e2e_settings_toml_read` — scaffold → read settings → expected defaults
8. `test_e2e_recents_persist_across_restarts` — open project, drop service, recreate, recents still there

**Commit scope:** `feat(studio): Phase 14a integration wiring — workspace + VCS e2e`

---

## 4. Threat Model

### T1: Path traversal on folder pick

**Risk:** User-supplied paths could escape intended boundaries (symlinks to `/etc`, paths with `..`).

**Mitigation:** All paths canonicalized via `std::fs::canonicalize()` before any filesystem operation. Reject paths that resolve outside the user's home directory or known safe roots. `tauri-plugin-dialog` already constrains the OS folder picker, but IPC accepts raw strings — validate there.

### T2: Artifact repo escapes to user repo

**Risk:** `gix` discovery could walk up from `.helios/artifacts/` and open the user's project `.git/`.

**Mitigation:** Use `gix::open_opts()` with `open_path_as_is(true)` — prevents parent-directory discovery. Test `test_artifact_repo_isolation` (Task 2, test #9) verifies this explicitly by placing a user `.git/` in the parent and confirming the gix repo does not reference it.

### T3: Concurrent scaffold race

**Risk:** Two Studio instances launched on the same project simultaneously could corrupt the scaffold.

**Mitigation:** Directory creation uses `std::fs::create_dir_all()` which is idempotent. File creation for `.gitignore` and `settings.toml` uses `OpenOptions::new().create_new(true)` — second writer gets `AlreadyExists` which is tolerated. Test `test_scaffold_idempotent` covers this.

### T4: `.gitignore` drift

**Risk:** Implementer paraphrases the gitignore content, omitting a critical exclusion.

**Mitigation:** The shipped `.helios/.gitignore` content is specified verbatim (from blueprint §4):
```
.local.toml
sessions/*.events.jsonl
memory/recall.cache.bin
artifacts/.git/
.cache/
```
Test `test_scaffold_writes_gitignore` verifies exact content match.

### T5: Sensitive data in artifact commits

**Risk:** Artifact content committed to `.helios/artifacts/.git/` could contain secrets.

**Mitigation:** 14a is byte-level — no content inspection. Phase 16 (extensibility) adds PreToolUse hooks that can intercept artifact writes. The `.helios/artifacts/.git/` is gitignored from the user's repo, so it doesn't leak to their remote. Cloud sync (v1.1) will need its own audit gate.

### T6: Large artifact commits

**Risk:** Unbounded artifact size could exhaust disk or cause gix OOM.

**Mitigation:** Content size limits are enforced at the `ArtifactPort` level (ART-19: Markdown 200KB, Code 500KB, etc.). `helios-vcs` operates below that layer. Add a configurable hard cap in `GixArtifactStore::commit_artifact()` (default 10MB) that returns `VcsError::ContentTooLarge`.

---

## 5. Success Criteria Mapping

| Success Criterion | Requirements | Tasks |
|---|---|---|
| SC1: Open-Project dialog with Open / Create / Recents; scaffold `.helios/`; scratch auto-create | WS-01, WS-02, WS-03, WS-04, WS-08 | T4, T5, T6 |
| SC2: `helios-vcs` with `open`, `commit_artifact`, `list_versions`, `diff` | VCS-01, VCS-02 | T1, T2, T3 |
| SC3: Sidebar toggle (Agent ↔ File-tree); HELIOS.md loaded; toggle persists per-project | WS-06, WS-07 | T7 |
| SC4: `cargo test -p helios-vcs` ≥ 8 tests (open-init, commit-roundtrip, list ordering, diff-blob, isolation, etc.) | VCS-01, VCS-02 | T1, T2, T3 |

### Requirement traceability

| Requirement | Description | Task(s) | Test coverage |
|---|---|---|---|
| **WS-01** | Open-Project dialog on launch | T5, T6 | 6 UI tests + 3 IPC tests |
| **WS-02** | Scratch auto-create | T4, T5 | test_create_scratch_dir, test_project_create_scratch |
| **WS-03** | Read settings.toml, restore last session, surface composer | T4, T5 | test_read_settings_toml, test_e2e_settings_toml_read |
| **WS-04** | Full `.helios/` scaffold on first use | T4 | test_scaffold_creates_full_subtree + idempotency + gitignore |
| **WS-05** | Session belongs to one project; switching unloads | T5 (project_open unloads prior) | test_project_open_scaffolds_and_returns_info |
| **WS-06** | HELIOS.md loaded into Plan-phase prompt prefix | T4 (load_helios_md), T8 (wiring) | test_load_helios_md, test_e2e_helios_md_loaded |
| **WS-07** | Sidebar toggle Agent ↔ File-tree, persists per-project | T7 | 8 sidebar toggle tests |
| **WS-08** | Recents list with pin/unpin/remove | T4, T5, T6 | recents tests in T4 + T5 + T6 |
| **VCS-01** | `helios-vcs` crate with ArtifactStore API, VersionRef = gix oid | T1, T2, T3 | all helios-vcs tests |
| **VCS-02** | Commits in `.helios/artifacts/.git/`, synthetic author, never user's `.git/` | T2, T8 | isolation test, synthetic author test |

---

## 6. Dependencies & Risk

| Risk | Impact | Mitigation |
|---|---|---|
| `gix` API instability (pre-1.0) | Compile breaks on version bump | Pin to exact minor; wrap in thin adapter layer |
| `gix` feature-flag bloat | Large compile time | Spike minimal feature set in Task 1; document chosen features |
| macOS filesystem case-insensitivity | `.Helios/` vs `.helios/` confusion | Canonicalize all paths; test on case-insensitive FS |
| `similar` crate diff quality | Suboptimal hunk boundaries | Acceptable for alpha; AST-aware diff in Phase 15 |
| Scaffold race with concurrent Studio launches | Corrupt `.helios/` | Idempotent ops + `create_new(true)` for files |

---

## 7. Open Questions for Implementation

1. **gix feature flags:** What is the minimal gix feature set for local-only init + commit + log + blob-read? Spike in Task 1 and document.
2. **Scratch dir timestamp format:** Plan uses local time (`YYYY-MM-DD-HHMM`) matching user expectations. If UTC is preferred for consistency, this is a one-line change.
3. **settings.toml schema:** What are the initial default keys? Suggest: `[general]`, `author_name`, `author_email`, `sidebar_mode`. Define during Task 4.
4. **HELIOS.md default content:** What ships in a freshly scaffolded HELIOS.md? Suggest: a comment header explaining the file's purpose + placeholder sections. Define during Task 4.
