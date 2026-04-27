//! Memory IPC commands -- CRUD, search, incognito, settings for frontend.
//!
//! This module provides:
//! - [`memory_list`]: List all memory entries for a project
//! - [`memory_search`]: Search entries by content substring
//! - [`memory_delete`]: Delete a memory entry by ID
//! - [`memory_update`]: Update a memory entry's content
//! - [`memory_toggle_incognito`]: Toggle incognito mode for a session
//! - [`memory_get_settings`]: Get memory settings for a project
//! - [`memory_update_settings`]: Update memory settings (with security policy)
//!
//! # Design
//!
//! Commands extract `MemoryService` from `AppState` via `Arc<RwLock<_>>`
//! and immediately drop the `RwLock` guard. Async operations use
//! `arc_port()` to avoid holding a lock across `.await` points
//! (clippy `await_holding_lock = "deny"`).
//!
//! The `_inner` pattern (from `ipc/artifact.rs`) is used for testability:
//! each Tauri command is a thin wrapper around an `_inner` async fn that
//! takes extracted dependencies directly.

use std::collections::HashSet;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use specta::Type;
use tokio::sync::RwLock;

use crate::services::memory::{MemoryEntry, MemoryPort, MemoryService, SettingsSource};

// ---------------------------------------------------------------------------
// Response types (Specta-compatible)
// ---------------------------------------------------------------------------

/// A memory entry response for frontend consumption.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct MemoryEntryResponse {
    /// Unique entry identifier.
    pub id: String,
    /// Memory content (full text).
    pub content: String,
    /// Short summary of the memory.
    pub summary: String,
    /// Project this entry belongs to.
    pub project_id: String,
    /// Source URI.
    pub source: String,
    /// When the remembered event actually happened (ms since epoch).
    pub valid_time: i64,
    /// When this entry was recorded in the store (ms since epoch).
    pub transaction_time: i64,
    /// When this entry was superseded (ms since epoch), or `None` if active.
    pub superseded_at: Option<i64>,
}

impl From<MemoryEntry> for MemoryEntryResponse {
    fn from(e: MemoryEntry) -> Self {
        Self {
            id: e.id,
            content: e.content,
            summary: e.summary,
            project_id: e.project_id,
            source: e.source,
            valid_time: e.valid_time,
            transaction_time: e.transaction_time,
            superseded_at: e.superseded_at,
        }
    }
}

/// Memory settings response for frontend consumption.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
pub struct MemorySettingsResponse {
    /// Custom storage path for memory data (user/enterprise only).
    pub storage_path: Option<String>,
    /// Whether memory collection is paused for this project.
    pub is_paused: bool,
    /// Whether global (cross-project) memory is enabled.
    pub global_memory_enabled: bool,
    /// True when a project config has attempted to override the storage path.
    /// Used by the frontend to render the MEM-S09 security banner proactively
    /// on settings load (Option A -- check at read time, not only on write error).
    pub override_attempted: bool,
}

// ---------------------------------------------------------------------------
// Inner logic (testable without Tauri State)
// ---------------------------------------------------------------------------

/// List all memory entries for a project.
///
/// # Errors
///
/// Returns `Err(String)` on storage error.
async fn memory_list_inner(
    port: Arc<dyn MemoryPort>,
    project_id: String,
) -> Result<Vec<MemoryEntryResponse>, String> {
    let entries = port.list(&project_id).await.map_err(|e| e.to_string())?;
    Ok(entries.into_iter().map(MemoryEntryResponse::from).collect())
}

/// Search memory entries by content substring within a project.
///
/// # Errors
///
/// Returns `Err(String)` on storage error.
async fn memory_search_inner(
    port: Arc<dyn MemoryPort>,
    project_id: String,
    query: String,
) -> Result<Vec<MemoryEntryResponse>, String> {
    let entries = port
        .search(&project_id, &query)
        .await
        .map_err(|e| e.to_string())?;
    Ok(entries.into_iter().map(MemoryEntryResponse::from).collect())
}

/// Delete a memory entry by ID.
///
/// # Errors
///
/// Returns `Err(String)` if the entry does not exist.
async fn memory_delete_inner(port: Arc<dyn MemoryPort>, entry_id: String) -> Result<(), String> {
    port.delete(&entry_id).await.map_err(|e| e.to_string())
}

/// Update a memory entry's content.
///
/// # Errors
///
/// Returns `Err(String)` if the entry does not exist.
async fn memory_update_inner(
    port: Arc<dyn MemoryPort>,
    entry_id: String,
    content: String,
) -> Result<(), String> {
    port.update(&entry_id, &content)
        .await
        .map_err(|e| e.to_string())
}

/// Toggle incognito mode for a session.
///
/// Returns the new incognito state (`true` = incognito ON).
///
/// # Errors
///
/// Returns `Err(String)` on internal state error.
async fn memory_toggle_incognito_inner(
    incognito_sessions: Arc<RwLock<HashSet<String>>>,
    session_id: String,
) -> Result<bool, String> {
    let mut sessions = incognito_sessions.write().await;
    if sessions.contains(&session_id) {
        sessions.remove(&session_id);
        Ok(false)
    } else {
        sessions.insert(session_id);
        Ok(true)
    }
}

/// Get memory settings for a project.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error.
async fn memory_get_settings_inner(
    service: &MemoryService,
    project_id: String,
) -> Result<MemorySettingsResponse, String> {
    let settings = service.settings().await;
    let is_paused = service.is_paused(&project_id).await;
    Ok(MemorySettingsResponse {
        storage_path: settings.storage_path,
        is_paused,
        global_memory_enabled: settings.global_memory_enabled,
        override_attempted: settings.override_attempted,
    })
}

/// Parse a source string into a [`SettingsSource`] enum.
///
/// # Errors
///
/// Returns `Err(String)` if the source string is not recognized.
fn parse_settings_source(source: &str) -> Result<SettingsSource, String> {
    match source.to_lowercase().as_str() {
        "user" => Ok(SettingsSource::User),
        "enterprise" => Ok(SettingsSource::Enterprise),
        "project" => Ok(SettingsSource::Project),
        other => Err(format!("Unknown settings source: {other}")),
    }
}

/// Update memory settings, enforcing security policy on storage path changes.
///
/// # T-09-01 mitigation
///
/// Parses `source` string to `SettingsSource` enum; rejects `"project"` for
/// storage_path changes (returns error containing "Security").
///
/// # Errors
///
/// Returns `Err(String)` on policy violation or internal error.
async fn memory_update_settings_inner(
    service: &MemoryService,
    _project_id: String,
    global_memory_enabled: Option<bool>,
    storage_path: Option<String>,
    source: Option<String>,
) -> Result<(), String> {
    // Apply global_memory_enabled if provided
    if let Some(enabled) = global_memory_enabled {
        service.set_global_memory_enabled(enabled).await;
    }

    // Apply storage_path if provided, with source validation
    if let Some(path) = storage_path {
        let src = match source {
            Some(ref s) => parse_settings_source(s)?,
            None => SettingsSource::User, // default to User if not specified
        };
        service
            .set_storage_path(path, src)
            .await
            .map_err(|e| format!("Security: {e}"))?;
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// Tauri IPC commands
// ---------------------------------------------------------------------------

/// List all memory entries for a project.
///
/// # Errors
///
/// Returns `Err(String)` on storage error.
#[tauri::command]
#[specta::specta]
pub async fn memory_list(
    project_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<Vec<MemoryEntryResponse>, String> {
    let port = {
        let svc = state.memory_service.read().await;
        svc.arc_port()
    };
    memory_list_inner(port, project_id).await
}

/// Search memory entries by content substring within a project.
///
/// # Errors
///
/// Returns `Err(String)` on storage error.
#[tauri::command]
#[specta::specta]
pub async fn memory_search(
    project_id: String,
    query: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<Vec<MemoryEntryResponse>, String> {
    let port = {
        let svc = state.memory_service.read().await;
        svc.arc_port()
    };
    memory_search_inner(port, project_id, query).await
}

/// Delete a memory entry by ID.
///
/// # Errors
///
/// Returns `Err(String)` if the entry does not exist.
#[tauri::command]
#[specta::specta]
pub async fn memory_delete(
    entry_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<(), String> {
    let port = {
        let svc = state.memory_service.read().await;
        svc.arc_port()
    };
    memory_delete_inner(port, entry_id).await
}

/// Update a memory entry's content.
///
/// # Errors
///
/// Returns `Err(String)` if the entry does not exist.
#[tauri::command]
#[specta::specta]
pub async fn memory_update(
    entry_id: String,
    content: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<(), String> {
    let port = {
        let svc = state.memory_service.read().await;
        svc.arc_port()
    };
    memory_update_inner(port, entry_id, content).await
}

/// Toggle incognito mode for a session.
///
/// Returns the new incognito state (`true` = incognito ON).
///
/// # Errors
///
/// Returns `Err(String)` on internal state error.
#[tauri::command]
#[specta::specta]
pub async fn memory_toggle_incognito(
    session_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<bool, String> {
    let incognito = state.incognito_sessions.clone();
    memory_toggle_incognito_inner(incognito, session_id).await
}

/// Get memory settings for a project.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error.
#[tauri::command]
#[specta::specta]
pub async fn memory_get_settings(
    project_id: String,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<MemorySettingsResponse, String> {
    let svc = state.memory_service.read().await;
    memory_get_settings_inner(&svc, project_id).await
}

/// Update memory settings, enforcing security policy on storage path changes.
///
/// # Errors
///
/// Returns `Err(String)` on policy violation or internal error.
#[tauri::command]
#[specta::specta]
pub async fn memory_update_settings(
    project_id: String,
    global_memory_enabled: Option<bool>,
    storage_path: Option<String>,
    source: Option<String>,
    state: tauri::State<'_, crate::app_state::AppState>,
) -> Result<(), String> {
    let svc = state.memory_service.read().await;
    memory_update_settings_inner(
        &svc,
        project_id,
        global_memory_enabled,
        storage_path,
        source,
    )
    .await
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::memory::InMemoryMemoryStore;

    /// Helper: create a test port as `Arc<dyn MemoryPort>`.
    fn test_port() -> Arc<dyn MemoryPort> {
        Arc::new(InMemoryMemoryStore::new())
    }

    /// Helper: create a test entry for a given project.
    fn make_entry(id: &str, project_id: &str, content: &str) -> MemoryEntry {
        let now = chrono::Utc::now().timestamp_millis();
        MemoryEntry {
            id: id.to_string(),
            content: content.to_string(),
            summary: format!("Summary of {id}"),
            project_id: project_id.to_string(),
            source: format!("helios:transcript/{project_id}/session-1"),
            valid_time: now,
            transaction_time: now,
            superseded_at: None,
        }
    }

    // Test 1: memory_list(project_id) returns entries scoped to that project
    #[tokio::test]
    async fn test_memory_list_returns_project_entries() {
        let port = test_port();
        let e1 = make_entry("e1", "proj-a", "entry one");
        let e2 = make_entry("e2", "proj-b", "entry two");
        port.store(e1).await.expect("store e1");
        port.store(e2).await.expect("store e2");

        let result = memory_list_inner(port, "proj-a".to_string())
            .await
            .expect("memory_list_inner should succeed");

        assert_eq!(result.len(), 1, "should only return proj-a entries");
        assert_eq!(result[0].id, "e1");
        assert_eq!(result[0].content, "entry one");
    }

    // Test 2: memory_search(project_id, query) returns matching entries
    #[tokio::test]
    async fn test_memory_search_returns_matching_entries() {
        let port = test_port();
        let e1 = make_entry("e1", "proj-a", "Rust async patterns");
        let e2 = make_entry("e2", "proj-a", "Python decorators");
        port.store(e1).await.expect("store e1");
        port.store(e2).await.expect("store e2");

        let result = memory_search_inner(port, "proj-a".to_string(), "rust".to_string())
            .await
            .expect("memory_search_inner should succeed");

        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "e1");
    }

    // Test 3: memory_delete(entry_id) removes entry; subsequent list omits it
    #[tokio::test]
    async fn test_memory_delete_removes_entry() {
        let port = test_port();
        let entry = make_entry("e1", "proj-a", "to be deleted");
        port.store(entry).await.expect("store");

        memory_delete_inner(port.clone(), "e1".to_string())
            .await
            .expect("memory_delete_inner should succeed");

        let list = memory_list_inner(port, "proj-a".to_string())
            .await
            .expect("memory_list_inner after delete");
        assert!(list.is_empty(), "entry should be removed after delete");
    }

    // Test 4: memory_update(entry_id, content) changes entry content
    #[tokio::test]
    async fn test_memory_update_changes_content() {
        let port = test_port();
        let entry = make_entry("e1", "proj-a", "original content");
        port.store(entry).await.expect("store");

        memory_update_inner(
            port.clone(),
            "e1".to_string(),
            "updated content".to_string(),
        )
        .await
        .expect("memory_update_inner should succeed");

        let list = memory_list_inner(port, "proj-a".to_string())
            .await
            .expect("list after update");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].content, "updated content");
    }

    // Test 5: memory_toggle_incognito(session_id) toggles incognito state; returns new state
    #[tokio::test]
    async fn test_memory_toggle_incognito_toggles_state() {
        let incognito: Arc<RwLock<HashSet<String>>> = Arc::new(RwLock::new(HashSet::new()));

        // First toggle: should enable incognito (true)
        let result = memory_toggle_incognito_inner(incognito.clone(), "session-1".to_string())
            .await
            .expect("first toggle should succeed");
        assert!(result, "first toggle should return true (incognito ON)");

        // Second toggle: should disable incognito (false)
        let result = memory_toggle_incognito_inner(incognito.clone(), "session-1".to_string())
            .await
            .expect("second toggle should succeed");
        assert!(!result, "second toggle should return false (incognito OFF)");
    }

    // Test 6: memory_get_settings(project_id) returns MemorySettingsResponse
    #[tokio::test]
    async fn test_memory_get_settings_returns_response() {
        let (svc, _store) = MemoryService::new_in_memory();

        let result = memory_get_settings_inner(&svc, "proj-a".to_string())
            .await
            .expect("memory_get_settings_inner should succeed");

        assert!(!result.is_paused, "default should not be paused");
        assert!(
            !result.global_memory_enabled,
            "default global_memory_enabled is false"
        );
        assert!(
            result.storage_path.is_none(),
            "default storage_path is None"
        );
        assert!(
            !result.override_attempted,
            "default override_attempted is false"
        );
    }

    // Test 7: memory_update_settings with storage_path + source=Project returns error containing "Security"
    #[tokio::test]
    async fn test_memory_update_settings_rejects_project_storage_path() {
        let (svc, _store) = MemoryService::new_in_memory();

        let result = memory_update_settings_inner(
            &svc,
            "proj-a".to_string(),
            None,
            Some("/tmp/evil".to_string()),
            Some("project".to_string()),
        )
        .await;

        assert!(result.is_err(), "project source should be rejected");
        let err = result.unwrap_err();
        assert!(
            err.contains("Security") || err.contains("security"),
            "error should mention security: {err}"
        );
    }

    // Test 8: memory_update_settings with storage_path + source=User succeeds
    #[tokio::test]
    async fn test_memory_update_settings_accepts_user_storage_path() {
        let (svc, _store) = MemoryService::new_in_memory();

        let result = memory_update_settings_inner(
            &svc,
            "proj-a".to_string(),
            None,
            Some("/home/user/.helios/memory".to_string()),
            Some("user".to_string()),
        )
        .await;

        assert!(result.is_ok(), "user source should be accepted");
    }

    // Test 9: AppState initializes with MemoryService (construction does not panic)
    #[test]
    fn test_app_state_has_memory_service() {
        let state = crate::app_state::AppState::new();
        // Verify the memory_service field exists and is accessible
        assert!(
            Arc::strong_count(&state.memory_service) >= 1,
            "memory_service should be initialised"
        );
        // Also verify incognito_sessions
        assert!(
            Arc::strong_count(&state.incognito_sessions) >= 1,
            "incognito_sessions should be initialised"
        );
    }

    // Test 10: After a failed memory_update_settings call with source=Project,
    //          memory_get_settings returns override_attempted: true
    #[tokio::test]
    async fn test_override_attempted_flag_set_after_project_attempt() {
        let (svc, _store) = MemoryService::new_in_memory();

        // First, verify override_attempted is false
        let settings_before = memory_get_settings_inner(&svc, "proj-a".to_string())
            .await
            .expect("get_settings before");
        assert!(
            !settings_before.override_attempted,
            "should be false initially"
        );

        // Attempt a project-source storage path override (should fail)
        let _ = memory_update_settings_inner(
            &svc,
            "proj-a".to_string(),
            None,
            Some("/tmp/evil".to_string()),
            Some("project".to_string()),
        )
        .await;

        // Now get_settings should show override_attempted: true
        let settings_after = memory_get_settings_inner(&svc, "proj-a".to_string())
            .await
            .expect("get_settings after");
        assert!(
            settings_after.override_attempted,
            "override_attempted should be true after project attempt"
        );
    }
}
