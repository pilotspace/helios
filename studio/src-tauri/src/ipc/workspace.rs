//! Workspace IPC commands — project open/create, recents, HELIOS.md, local settings.
//!
//! This module provides:
//! - [`project_open`]: Open a project, scaffolding `.helios/` if needed, add to recents
//! - [`project_create_workspace`]: Create a new named workspace directory with scaffold
//! - [`project_create_scratch`]: Create a timestamped scratch workspace
//! - [`project_list_recents`]: List recently opened projects (pinned first)
//! - [`project_pin_recent`]: Pin a project to top of recents list
//! - [`project_unpin_recent`]: Unpin a project from top of recents list
//! - [`project_remove_recent`]: Remove a project from recents list
//! - [`project_read_helios_md`]: Read project-scoped HELIOS.md content
//! - [`project_write_helios_md`]: Write project-scoped HELIOS.md content
//! - [`project_read_local_setting`]: Read a key from `.helios/.local.toml`
//! - [`project_write_local_setting`]: Write a key to `.helios/.local.toml`
//!
//! # Design
//!
//! All commands delegate to [`WorkspaceService`] which performs synchronous
//! filesystem I/O. This is safe because Tauri IPC command handlers already
//! run on a blocking thread pool — async I/O would add complexity without
//! throughput benefit for these small files.
//!
//! Path safety: user-supplied paths are canonicalized where the target exists.
//! For `project_create_workspace`, the parent directory is canonicalized and
//! the `name` parameter is validated to reject path separators and `..`.

use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_state::AppState;
use crate::services::workspace::{RecentProject, WorkspaceService};

// ---------------------------------------------------------------------------
// Response types
// ---------------------------------------------------------------------------

/// Project information returned after opening or creating a workspace.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ProjectInfo {
    /// Canonical absolute path to the project root.
    pub path: String,
    /// Display name (last path component).
    pub name: String,
    /// Whether `.helios/` existed before this open (false = freshly scaffolded).
    pub has_helios: bool,
    /// Whether `HELIOS.md` exists in the `.helios/` directory.
    pub helios_md_exists: bool,
}

/// Recent project entry for frontend display.
///
/// Mirrors [`RecentProject`] with `specta::Type` for TypeScript binding
/// generation, following the `SessionMetaResponse` pattern.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct RecentProjectResponse {
    /// Absolute path to the project root.
    pub path: String,
    /// Display name.
    pub name: String,
    /// Whether pinned to top of list.
    pub pinned: bool,
    /// Unix timestamp (ms) when last opened.
    pub last_opened: i64,
}

impl From<&RecentProject> for RecentProjectResponse {
    fn from(r: &RecentProject) -> Self {
        Self {
            path: r.path.clone(),
            name: r.name.clone(),
            pinned: r.pinned,
            last_opened: r.last_opened,
        }
    }
}

// ---------------------------------------------------------------------------
// Extracted helpers (testable without Tauri runtime)
// ---------------------------------------------------------------------------

/// Validate a workspace name: no path separators, no `..`, no empty.
fn validate_workspace_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("Workspace name cannot be empty".to_string());
    }
    if name.contains('/') || name.contains('\\') {
        return Err("Workspace name cannot contain path separators".to_string());
    }
    if name == ".." || name == "." {
        return Err("Workspace name cannot be '.' or '..'".to_string());
    }
    Ok(())
}

/// Open a project: check `.helios/` pre-existence, scaffold, build [`ProjectInfo`].
///
/// # Errors
///
/// Returns `Err` if the path does not exist, cannot be canonicalized, or
/// scaffold fails.
pub(crate) fn open_project(svc: &WorkspaceService, path: &str) -> Result<ProjectInfo, String> {
    let raw_path = Path::new(path);

    // The path must exist for canonicalization.
    if !raw_path.exists() {
        return Err(format!("Path does not exist: {path}"));
    }

    // Must be a directory, not a file.
    if !raw_path.is_dir() {
        return Err(format!("Path is not a directory: {path}"));
    }

    let canonical = raw_path
        .canonicalize()
        .map_err(|e| format!("Failed to canonicalize path: {e}"))?;

    // Check if .helios/ existed before scaffold (for UI differentiation).
    let had_helios = canonical.join(".helios").is_dir();

    svc.scaffold(&canonical)?;
    svc.add_recent(&canonical)?;

    let name = canonical
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| canonical.to_string_lossy().to_string());

    let helios_md_exists = canonical.join(".helios").join("HELIOS.md").is_file();

    Ok(ProjectInfo {
        path: canonical.to_string_lossy().to_string(),
        name,
        has_helios: had_helios,
        helios_md_exists,
    })
}

/// Create a named workspace under `parent_dir`.
///
/// # Errors
///
/// Returns `Err` if parent doesn't exist, name is invalid, or scaffold fails.
pub(crate) fn create_workspace(
    svc: &WorkspaceService,
    parent_dir: &str,
    name: &str,
) -> Result<ProjectInfo, String> {
    validate_workspace_name(name)?;

    let parent = Path::new(parent_dir);
    if !parent.exists() {
        return Err(format!("Parent directory does not exist: {parent_dir}"));
    }

    let parent_canonical = parent
        .canonicalize()
        .map_err(|e| format!("Failed to canonicalize parent: {e}"))?;

    let project_path = parent_canonical.join(name);
    std::fs::create_dir_all(&project_path)
        .map_err(|e| format!("Failed to create workspace directory: {e}"))?;

    svc.scaffold(&project_path)?;
    svc.add_recent(&project_path)?;

    let helios_md_exists = project_path.join(".helios").join("HELIOS.md").is_file();

    Ok(ProjectInfo {
        path: project_path.to_string_lossy().to_string(),
        name: name.to_string(),
        has_helios: false, // freshly created
        helios_md_exists,
    })
}

/// Create a scratch workspace.
///
/// # Errors
///
/// Returns `Err` if scratch creation or scaffold fails.
pub(crate) fn create_scratch(svc: &WorkspaceService) -> Result<ProjectInfo, String> {
    let scratch_path = svc.create_scratch()?;
    svc.add_recent(&scratch_path)?;

    let name = scratch_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "scratch".to_string());

    let helios_md_exists = scratch_path.join(".helios").join("HELIOS.md").is_file();

    Ok(ProjectInfo {
        path: scratch_path.to_string_lossy().to_string(),
        name,
        has_helios: false, // freshly created
        helios_md_exists,
    })
}

// ---------------------------------------------------------------------------
// IPC commands
// ---------------------------------------------------------------------------

/// Open a project directory, scaffolding `.helios/` if needed.
///
/// Canonicalizes the path, checks for pre-existing `.helios/` directory,
/// runs idempotent scaffold, adds to recents, and returns [`ProjectInfo`].
///
/// # Errors
///
/// Returns `Err(String)` if the path does not exist or scaffold fails.
#[tauri::command]
#[specta::specta]
pub async fn project_open(
    path: String,
    state: State<'_, AppState>,
) -> Result<ProjectInfo, String> {
    let svc = Arc::clone(&state.workspace);
    open_project(&svc, &path)
}

/// Create a new named workspace under `parent_dir`.
///
/// Validates the name (no path separators, no `..`), creates the directory,
/// scaffolds `.helios/`, adds to recents.
///
/// # Errors
///
/// Returns `Err(String)` if parent doesn't exist, name is invalid, or I/O fails.
#[tauri::command]
#[specta::specta]
pub async fn project_create_workspace(
    parent_dir: String,
    name: String,
    state: State<'_, AppState>,
) -> Result<ProjectInfo, String> {
    let svc = Arc::clone(&state.workspace);
    create_workspace(&svc, &parent_dir, &name)
}

/// Create a timestamped scratch workspace.
///
/// Creates `~/Documents/Helios/scratch/<timestamp>/` with a full `.helios/`
/// scaffold and adds to recents.
///
/// # Errors
///
/// Returns `Err(String)` on I/O failure.
#[tauri::command]
#[specta::specta]
pub async fn project_create_scratch(
    state: State<'_, AppState>,
) -> Result<ProjectInfo, String> {
    let svc = Arc::clone(&state.workspace);
    create_scratch(&svc)
}

/// List recently opened projects, sorted: pinned first, then most recent.
///
/// # Errors
///
/// Returns `Err(String)` on I/O failure reading recents file.
#[tauri::command]
#[specta::specta]
pub async fn project_list_recents(
    state: State<'_, AppState>,
) -> Result<Vec<RecentProjectResponse>, String> {
    let svc = Arc::clone(&state.workspace);
    let recents = svc.list_recents()?;
    Ok(recents.iter().map(RecentProjectResponse::from).collect())
}

/// Pin a project to the top of the recents list.
///
/// # Errors
///
/// Returns `Err(String)` if the path is not in recents or on I/O failure.
#[tauri::command]
#[specta::specta]
pub async fn project_pin_recent(
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let svc = Arc::clone(&state.workspace);
    svc.pin_recent(Path::new(&path))
}

/// Unpin a project from the top of the recents list.
///
/// # Errors
///
/// Returns `Err(String)` if the path is not in recents or on I/O failure.
#[tauri::command]
#[specta::specta]
pub async fn project_unpin_recent(
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let svc = Arc::clone(&state.workspace);
    svc.unpin_recent(Path::new(&path))
}

/// Remove a project from the recents list.
///
/// No-op if the path is not in recents.
///
/// # Errors
///
/// Returns `Err(String)` on I/O failure.
#[tauri::command]
#[specta::specta]
pub async fn project_remove_recent(
    path: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let svc = Arc::clone(&state.workspace);
    svc.remove_recent(Path::new(&path))
}

/// Read the content of `<project>/.helios/HELIOS.md`.
///
/// # Errors
///
/// Returns `Err(String)` if the file does not exist or cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn project_read_helios_md(
    path: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let svc = Arc::clone(&state.workspace);
    svc.load_helios_md(Path::new(&path))
}

/// Write content to `<project>/.helios/HELIOS.md`.
///
/// # Errors
///
/// Returns `Err(String)` if the file cannot be written.
#[tauri::command]
#[specta::specta]
pub async fn project_write_helios_md(
    path: String,
    content: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let svc = Arc::clone(&state.workspace);
    svc.write_helios_md(Path::new(&path), &content)
}

/// Read a single key from `<project>/.helios/.local.toml`.
///
/// Returns `Ok(None)` if the file doesn't exist or the key is absent.
///
/// # Errors
///
/// Returns `Err(String)` if the file exists but contains invalid TOML.
#[tauri::command]
#[specta::specta]
pub async fn project_read_local_setting(
    path: String,
    key: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let svc = Arc::clone(&state.workspace);
    svc.read_local_setting(Path::new(&path), &key)
}

/// Write a key-value pair to `<project>/.helios/.local.toml`.
///
/// Creates the file if it doesn't exist. Preserves other keys.
///
/// # Errors
///
/// Returns `Err(String)` on I/O or parse failure.
#[tauri::command]
#[specta::specta]
pub async fn project_write_local_setting(
    path: String,
    key: String,
    value: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let svc = Arc::clone(&state.workspace);
    svc.write_local_setting(Path::new(&path), &key, &value)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;

    /// Create a test WorkspaceService backed by temp directories.
    fn test_svc(tmp: &Path) -> WorkspaceService {
        let home = tmp.join("home");
        let docs = tmp.join("documents");
        fs::create_dir_all(&home).expect("create home");
        fs::create_dir_all(&docs).expect("create docs");
        WorkspaceService::with_roots(home, docs)
    }

    // ── 1. project_open scaffolds and returns info ────────────────────────

    #[test]
    fn test_project_open_scaffolds_and_returns_info() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());
        let project = tmp.path().join("my-project");
        fs::create_dir_all(&project).expect("create project");

        let info = open_project(&svc, project.to_str().unwrap()).expect("open should succeed");

        assert_eq!(info.name, "my-project");
        assert!(!info.has_helios, "fresh project should not have pre-existing .helios");
        assert!(info.helios_md_exists, "scaffold creates HELIOS.md");
        assert!(
            Path::new(&info.path).join(".helios").is_dir(),
            ".helios/ should exist after open"
        );
    }

    // ── 2. project_open with existing .helios ─────────────────────────────

    #[test]
    fn test_project_open_existing_helios_dir() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());
        let project = tmp.path().join("existing-project");
        let helios_dir = project.join(".helios");
        fs::create_dir_all(&helios_dir).expect("create .helios");
        // Pre-create HELIOS.md
        fs::write(helios_dir.join("HELIOS.md"), "existing content").expect("write");

        let info = open_project(&svc, project.to_str().unwrap()).expect("open should succeed");

        assert!(info.has_helios, "should detect pre-existing .helios/");
        assert!(info.helios_md_exists);
        // Content should be preserved (scaffold is idempotent)
        let content = fs::read_to_string(helios_dir.join("HELIOS.md")).expect("read");
        assert_eq!(content, "existing content");
    }

    // ── 3. project_create_workspace ───────────────────────────────────────

    #[test]
    fn test_project_create_workspace() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());
        let parent = tmp.path().join("workspaces");
        fs::create_dir_all(&parent).expect("create parent");

        let info =
            create_workspace(&svc, parent.to_str().unwrap(), "new-project").expect("create");

        assert_eq!(info.name, "new-project");
        assert!(!info.has_helios, "freshly created workspace");
        assert!(info.helios_md_exists);
        assert!(Path::new(&info.path).join(".helios").is_dir());

        // Should appear in recents
        let recents = svc.list_recents().expect("list");
        assert_eq!(recents.len(), 1);
    }

    // ── 4. project_create_scratch ─────────────────────────────────────────

    #[test]
    fn test_project_create_scratch() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());

        let info = create_scratch(&svc).expect("create scratch");

        assert!(!info.has_helios);
        assert!(info.helios_md_exists);
        assert!(
            Path::new(&info.path).join(".helios").is_dir(),
            "scratch should have .helios/"
        );
        // Name should be a timestamp-like string
        assert!(
            !info.name.is_empty(),
            "scratch name should be a timestamp string"
        );
    }

    // ── 5. project_list_recents empty ─────────────────────────────────────

    #[test]
    fn test_project_list_recents_empty() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());

        let recents = svc.list_recents().expect("list");
        assert!(recents.is_empty(), "no recents initially");
    }

    // ── 6. project_list_recents ordered ───────────────────────────────────

    #[test]
    fn test_project_list_recents_ordered() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());

        // Add three projects with small delays for distinct timestamps.
        svc.add_recent(Path::new("/projects/alpha")).expect("add");
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/beta")).expect("add");
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/gamma")).expect("add");

        let recents = svc.list_recents().expect("list");
        assert_eq!(recents.len(), 3);
        // Most recent first
        assert_eq!(recents[0].path, "/projects/gamma");
        assert_eq!(recents[1].path, "/projects/beta");
        assert_eq!(recents[2].path, "/projects/alpha");

        // Convert through response type for coverage
        let responses: Vec<RecentProjectResponse> =
            recents.iter().map(RecentProjectResponse::from).collect();
        assert_eq!(responses[0].path, "/projects/gamma");
    }

    // ── 7. pin/unpin ──────────────────────────────────────────────────────

    #[test]
    fn test_project_pin_unpin() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());

        svc.add_recent(Path::new("/projects/alpha")).expect("add");
        std::thread::sleep(std::time::Duration::from_millis(5));
        svc.add_recent(Path::new("/projects/beta")).expect("add");

        // Pin alpha — should jump to top despite being older
        svc.pin_recent(Path::new("/projects/alpha")).expect("pin");
        let recents = svc.list_recents().expect("list after pin");
        assert_eq!(recents[0].path, "/projects/alpha");
        assert!(recents[0].pinned);

        // Unpin alpha — beta (newer) should be first
        svc.unpin_recent(Path::new("/projects/alpha")).expect("unpin");
        let recents = svc.list_recents().expect("list after unpin");
        assert_eq!(recents[0].path, "/projects/beta");
        assert!(!recents[0].pinned);
    }

    // ── 8. project_open rejects invalid path ──────────────────────────────

    #[test]
    fn test_project_open_rejects_invalid_path() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());

        let result = open_project(&svc, "/nonexistent/path/that/does/not/exist");
        assert!(result.is_err(), "should reject nonexistent path");
        assert!(
            result.unwrap_err().contains("does not exist"),
            "error should mention path doesn't exist"
        );
    }

    // ── Bonus: workspace name validation ──────────────────────────────────

    #[test]
    fn test_validate_workspace_name_rejects_separators() {
        assert!(validate_workspace_name("").is_err());
        assert!(validate_workspace_name("foo/bar").is_err());
        assert!(validate_workspace_name("foo\\bar").is_err());
        assert!(validate_workspace_name("..").is_err());
        assert!(validate_workspace_name(".").is_err());
        assert!(validate_workspace_name("valid-name").is_ok());
        assert!(validate_workspace_name("my_project").is_ok());
    }

    // ── HELIOS.md read/write round-trip ───────────────────────────────────

    #[test]
    fn test_helios_md_round_trip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());
        let project = tmp.path().join("md-project");
        fs::create_dir_all(&project).expect("create project");
        svc.scaffold(&project).expect("scaffold");

        let custom = "# Custom Instructions\nDo X, Y, Z.\n";
        svc.write_helios_md(&project, custom).expect("write");

        let content = svc.load_helios_md(&project).expect("read");
        assert_eq!(content, custom);
    }

    // ── Local settings round-trip ─────────────────────────────────────────

    #[test]
    fn test_local_setting_round_trip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let svc = test_svc(tmp.path());
        let project = tmp.path().join("settings-project");
        fs::create_dir_all(&project).expect("create project");
        svc.scaffold(&project).expect("scaffold");

        // Write and read back
        svc.write_local_setting(&project, "theme", "dark")
            .expect("write");
        let value = svc
            .read_local_setting(&project, "theme")
            .expect("read");
        assert_eq!(value.as_deref(), Some("dark"));

        // Missing key returns None
        let missing = svc
            .read_local_setting(&project, "nonexistent")
            .expect("read missing");
        assert!(missing.is_none());
    }
}
