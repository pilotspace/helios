//! Repo intelligence IPC commands.
//!
//! Exposes read-only project-repo state to the frontend via:
//!
//! - [`repo_intel_get`] — scan (or return cached) [`ProjectRepoIntelResponse`]
//!   for the given workspace path.
//!
//! The underlying [`RepoIntelService`] caches results for 60 seconds, so
//! rapid successive calls from the UI do not re-scan the `.git/` directory.

use tauri::State;

use crate::app_state::AppState;
use crate::services::repo_intel::ProjectRepoIntelResponse;

/// Return cached or freshly-scanned project-repo intelligence.
///
/// # Parameters
///
/// - `workspace_path`: Absolute path to the project root (the directory
///   containing `.git/`). Pass the active workspace path from the frontend.
///
/// # Returns
///
/// [`ProjectRepoIntelResponse`] with `has_project_repo = false` when no `.git/`
/// directory is found at `workspace_path`. All other fields are empty/zero in
/// that case — the caller should hide the Repo Intel section in the UI.
///
/// # Errors
///
/// Returns `Err(String)` if the scan fails for reasons other than a missing
/// `.git/` (e.g., gitoxide open failure, I/O error inside spawn_blocking).
#[tauri::command]
#[specta::specta]
pub async fn repo_intel_get(
    state: State<'_, AppState>,
    workspace_path: String,
) -> Result<ProjectRepoIntelResponse, String> {
    let svc = state.repo_intel.read().await;
    svc.get_or_scan(workspace_path).await
}
