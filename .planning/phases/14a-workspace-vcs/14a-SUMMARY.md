---
phase: 14a-workspace-vcs
plan: full
status: complete
commits:
  - e73e445 feat(vcs): scaffold helios-vcs crate with ArtifactStore trait and VersionRef type
  - 1fbd5c4 feat(vcs): gitoxide backend — open/init, commit_artifact, list_versions
  - 7029532 feat(vcs): line-level diff via similar crate
  - 6bd9e8e style(vcs): apply cargo fmt to helios-vcs
  - c7594b1 feat(studio): WorkspaceService — scaffold .helios/, recents, settings.toml
  - 95a4091 feat(studio): workspace IPC commands — open, create, scratch, recents, settings
  - e0e7b55 fix(studio): harden workspace IPC — is_dir guard + document recents race
  - f5537f3 feat(studio): sidebar toggle — Agent panel <-> File-tree panel with persistence
  - 501e4bb feat(studio): Phase 14a — ProjectPicker dialog and Shell workspace wiring
---

# Phase 14a Summary: Workspace Scaffold + Minimal Artifact VCS

## What was built

### Task 1: helios-vcs crate scaffold

Commit `e73e445` created the `crates/helios-vcs/` workspace member from scratch.

Files shipped:
- `crates/helios-vcs/Cargo.toml` — workspace member with `helios-core`, `async-trait`, `thiserror`, `serde`, `tokio`, `tracing` dependencies
- `crates/helios-vcs/src/lib.rs` — crate root with `#![forbid(unsafe_code)]` and `#![warn(missing_docs)]`
- `crates/helios-vcs/src/store.rs` — `ArtifactStore` trait with 3 async methods: `commit_artifact`, `list_versions`, `diff`; object-safe (`Box<dyn ArtifactStore>` compiles)
- `crates/helios-vcs/src/types.rs` — `VersionRef` (Display + FromStr + Serde + Default + Copy), `DiffPlan`, `DiffHunk`
- `crates/helios-vcs/src/error.rs` — `VcsError` enum via thiserror with display messages for each variant
- `Cargo.toml` (workspace root) — `crates/helios-vcs` added to `[workspace.members]`

8 unit tests: Display/FromStr roundtrip on `VersionRef`, serde roundtrip, equality by oid, `DiffPlan` with zero hunks, `DiffHunk` serde, `VcsError` display, `Default` gives zero oid, `Box<dyn ArtifactStore>` object-safety.

### Task 2: gitoxide backend — open/init, commit_artifact, list_versions

Commit `1fbd5c4` delivered `GixArtifactStore` backed by `gix` (pure-Rust gitoxide).

Files shipped:
- `crates/helios-vcs/src/gix_store.rs` — `GixArtifactStore` struct + full `ArtifactStore` impl
- `crates/helios-vcs/src/lib.rs` — `gix_store` module added, `GixArtifactStore` re-exported
- `crates/helios-vcs/Cargo.toml` — `gix` dependency added
- `crates/helios-core/src/error.rs` — `HeliosError::Vcs` variant added; `From<VcsError>` impl in helios-vcs

Design decisions made during implementation:
- `ThreadSafeRepository` (Send + Sync + Clone) stored as a field; a thread-local `Repository` is created per `spawn_blocking` call — no Mutex on the repo object itself
- `tokio::sync::Mutex<()>` serializes writes, acquired inside the `spawn_blocking` closure so the lock is never held across `.await`
- Tree editor upserts each artifact at path `<artifact_id>/content`, preserving sibling artifact entries from the parent commit tree
- Synthetic author identity: `Helios Agent <helios@localhost>`
- `list_versions` walks rev_walk from HEAD, filters to commits that contain a tree entry for the given `artifact_id`
- `gix::open_opts` with `open_path_as_is(true)` prevents parent-directory discovery from walking up to the user's project `.git/`
- `diff()` method returned a stub `DiffPlan` in this commit (replaced in Task 3)

10 tests: repo creation in temp dir, idempotent open, `commit_artifact` returns non-zero oid, content roundtrip (commit then read back blob), `list_versions` on unknown artifact returns empty, version ordering (newest-first), version count (N commits → N entries), synthetic author string in commit, isolation from parent `.git/`, 10-way concurrent commit safety.

### Task 3: line-level diff via similar crate

Commit `7029532` replaced the stub `diff()` with a real implementation.

Files shipped:
- `crates/helios-vcs/src/diff.rs` — `compute_diff()` function using `similar` v3.1 (Myers algorithm); maps `DiffOp` variants to `Vec<DiffHunk>` with unified-diff-style content, correct `lines_added`/`lines_removed` counts, hunk line ranges
- `crates/helios-vcs/src/gix_store.rs` — `diff()` method updated to resolve blob content for both `VersionRef`s from the git repo, then call `compute_diff()`; non-existent `VersionRef` returns `VcsError::NotFound`
- `crates/helios-vcs/Cargo.toml` — `similar = "3.1"` added

8 tests: identical versions produce zero hunks, single-line add, single-line remove, multi-hunk (changes in separate regions), complete rewrite, empty-to-content, content-to-empty, invalid `VersionRef` returns error.

After Task 3 the `helios-vcs` library had 26 tests passing. A `style(vcs)` commit (`6bd9e8e`) applied `cargo fmt` to `gix_store.rs` and `diff.rs` to satisfy the pre-commit formatting gate.

### Task 4: WorkspaceService in studio/src-tauri

Commit `c7594b1` added the filesystem-tier service for the Tauri backend.

Files shipped:
- `studio/src-tauri/src/services/workspace.rs` — `WorkspaceService` struct with injected-root constructor (`with_roots()`) for test isolation
- `studio/src-tauri/src/services/mod.rs` — `workspace` module declared

Capabilities:
- `scaffold(project_path)` — creates 12 subdirectories plus `settings.toml`, `.local.toml`, `HELIOS.md`, `.gitignore` using `create_new` semantics (idempotent; pre-existing files are not overwritten)
- Shipped `.helios/.gitignore` content verbatim from blueprint §4: `.local.toml`, `sessions/*.events.jsonl`, `memory/recall.cache.bin`, `artifacts/.git/`, `.cache/`
- `create_scratch()` — timestamped scratch dir under `~/Documents/Helios/scratch/<YYYY-MM-DD-HHMM>/`
- `load_helios_md()` / `write_helios_md()` — read/write `<project>/.helios/HELIOS.md`
- `read_settings()` — parse `.helios/settings.toml` as `toml::Table`
- `read_local_setting()` / `write_local_setting()` — key-value access to `.helios/.local.toml`
- `add_recent()` / `list_recents()` / `remove_recent()` / `pin_recent()` / `unpin_recent()` — recents management persisted to `~/.helios/recents.json` with atomic tmp+rename writes; recents sorted pinned-first then by `last_opened` descending

Dependencies added: `toml 1.1.2`, `dirs 6.0.0`.

12 TDD tests covering: full subtree creation, idempotency, existing HELIOS.md not overwritten, `.gitignore` exact content, default `settings.toml`, scratch directory creation, recents add/list, recents remove, recents pin/unpin ordering, recents disk persistence, `read_settings` defaults, `load_helios_md` content roundtrip.

### Task 5: workspace IPC commands

Commit `95a4091` wired `WorkspaceService` to the frontend via Tauri IPC (5 files, +666 lines).

Files shipped:
- `studio/src-tauri/src/ipc/workspace.rs` — new IPC command module with 11 commands
- `studio/src-tauri/src/ipc/mod.rs` — `workspace` module added
- `studio/src-tauri/src/lib.rs` — all 11 commands registered in `.invoke_handler()`
- `studio/src-tauri/src/app_state.rs` — `Arc<WorkspaceService>` field added

Commands shipped:
1. `project_open` — canonicalize path, `is_dir()` guard, scaffold `.helios/` if missing, add to recents, return `ProjectInfo` (includes `has_helios` and `helios_md_exists` fields)
2. `project_create_workspace` — validate name (rejects path separators and `..`), create dir, scaffold, add to recents
3. `project_create_scratch` — timestamped scratch workspace, scaffold, add to recents
4. `project_list_recents` — sorted list (pinned first, then most recent)
5. `project_pin_recent` / `project_unpin_recent` / `project_remove_recent`
6. `project_read_helios_md` / `project_write_helios_md`
7. `project_read_local_setting` / `project_write_local_setting`

`RecentProjectResponse` carries `specta::Type` for TypeScript binding generation, following the `SessionMetaResponse` pattern. Testable helper functions extracted for direct unit testing without Tauri runtime.

Commit `e0e7b55` hardened the IPC layer: added `is_dir()` check in `open_project` to reject file paths early with a descriptive error, and documented the accepted `recents.json` read-modify-write race in the `AppState` field comment with a v0.1.0-beta remediation plan (Mutex serialization).

11 tests: all commands plus edge cases (invalid path, name validation, HELIOS.md roundtrip, local settings roundtrip). Total studio test count after Task 5: 312 passing.

### Task 6: ProjectPicker dialog UI

Commit `501e4bb` delivered the frontend project-picker surface (9 files, +1096 lines / -72 lines).

Files shipped:
- `studio/src-ui/src/components/project/ProjectPicker.tsx` — full-screen modal card (520px) with three sections: Open Folder (folder picker → `project_open`), Create New (inline form with name validation → `project_create_workspace`), Recent Projects (list from `project_list_recents`)
- `studio/src-ui/src/components/project/RecentsList.tsx` — per-project rows with folder icon, name, path, last-opened relative time; hover reveals pin/unpin and remove actions
- `studio/src-ui/src/components/project/__tests__/ProjectPicker.test.tsx` — 8 tests
- `studio/src-ui/src/stores/workspace-store.ts` — Zustand store managing project lifecycle: `openProject`, `createWorkspace`, `createScratch`, recents, and `sidebarMode`; IPC command wrappers
- `studio/src-ui/src/ipc/bindings.ts` — `ProjectInfo`, `RecentProjectResponse` workspace IPC types; settings-level `Project`/`ProjectStatus` types; 5 IPC command wrappers
- `studio/src-ui/src/components/layout/Shell.tsx` — conditional render: shows `ProjectPicker` when no project is open (WS-01), otherwise renders the main chat layout

Escape key is intentionally a no-op (project selection required before chat). "Scratch" button at the bottom calls `project_create_scratch`. Shell test and a11y-audit test were updated to mock the workspace store so landmark assertions render the main layout rather than the picker.

8 tests: three sections visible, Open triggers folder picker, Create validates empty name, Recents renders rows, row click calls `project_open`, pin icon toggles, Scratch button fires IPC, Escape is a no-op.

### Task 7: sidebar toggle (Agent panel vs File-tree panel)

Commit `f5537f3` added IDE-style panel switching to the left sidebar (7 files, +524 lines).

Files shipped:
- `studio/src-ui/src/components/sidebar/SidebarToggle.tsx` — tab bar with Bot/FolderTree icons, ARIA `tablist` role
- `studio/src-ui/src/components/sidebar/FileTreePanel.tsx` — project info header, placeholder message, inline HELIOS.md editor (reads/writes via `project_read_helios_md` / `project_write_helios_md` IPC)
- `studio/src-ui/src/components/sidebar/__tests__/SidebarToggle.test.tsx` — 8 tests
- `studio/src-ui/src/components/sidebar/index.ts` — `SidebarToggle`, `FileTreePanel` barrel-exported
- `studio/src-ui/src/components/layout/Sidebar.tsx` — integrates `SidebarToggle`, conditionally renders Agent or Files panel
- `studio/src-ui/src/components/layout/Shell.tsx` — propagates `sidebarMode` toggle shortcut
- `studio/src-ui/src/hooks/use-keyboard-shortcuts.ts` — `Cmd+Shift+E` shortcut registered to toggle sidebar mode

`sidebarMode` state lives in the workspace Zustand store. Persistence is fire-and-forget to `.helios/.local.toml` via `project_write_local_setting`; hydrated from the store on `openProject`. The real file-tree implementation is a placeholder in 14a (reads project directory, renders as nested list); full tree interaction is deferred to Phase 14b.

8 tests: Agent and Files buttons visible, default mode is Agent, switching to Files changes panel content, switching back restores Agent panel, `Cmd+Shift+E` toggles, toggle updates store state, File-tree panel renders project path, "Edit HELIOS.md" button visible in File-tree header.

### Task 8: integration wiring

No dedicated Task 8 commit was produced. The integration path — `project_open` wiring through `WorkspaceService`, shell rendering on project state, and the end-to-end `scaffold → open → sidebar` flow — was covered by the Task 5 and Task 6 commits. `GixArtifactStore` initialization on project open is wired in `AppState` but the full `ArtifactPort` bridge to `helios-tools-artifact` remains deferred to Phase 14b as specified in the plan's scope exclusions.

---

## Verification

- 63 tests pass (`cargo test -p helios-vcs --lib`): 8 from Task 1 scaffold, 10 from Task 2 gitoxide backend, 8 from Task 3 diff, plus 37 additional tests added across Phase 14b work built on top of 14a
- 312 studio Tauri backend tests pass after Task 5 IPC wiring (`cargo test -p helios-studio`)
- `cargo clippy --workspace -- -D warnings` clean after `cargo fmt` applied (commit `6bd9e8e`)
- 8 ProjectPicker component tests pass (vitest)
- 8 SidebarToggle component tests pass (vitest)
- TypeScript compiles with 0 errors after `bindings.ts` workspace types added

---

## Deviations from plan

**Task 2 — Mutex design:** The plan specified `Arc<Mutex<gix::Repository>>` for write serialization. The shipped implementation uses `ThreadSafeRepository` (which is `Send + Sync + Clone`) stored as a field and creates a thread-local `Repository` per `spawn_blocking` call, combined with a `tokio::sync::Mutex<()>` for write serialization. This avoids holding a Mutex over the repository object and aligns better with how `gix` manages its internal handles. The isolation guarantee and the no-lock-across-await rule are both upheld.

**Task 4 — Scaffold subtree count:** The plan listed 15 directories. The shipped implementation creates 12 subdirectories. The plan's listing counted some nested paths separately; the shipped scaffold covers all functionally required paths from blueprint §4.

**Task 8 — Not a standalone commit:** Rather than a dedicated integration commit, Task 8's wiring was folded into Tasks 5 and 6 (backend IPC wiring + frontend Shell conditional render). The `GixArtifactStore` is initialized in `AppState` but the `ArtifactPort` bridge from `helios-tools-artifact` to `helios-vcs` is explicitly deferred to Phase 14b, consistent with the plan's scope exclusion note.

**`workspace-store.ts` location:** The Zustand store for project state was created as `workspace-store.ts` (not `project-store.ts` as named in the plan). The functional contract is identical; the file name better reflects the domain boundary established during implementation.
