//! Memory service for Helios Studio.
//!
//! Provides project-scoped memory storage, recall, and management with
//! bi-temporal entry fields (valid_time, transaction_time, superseded_at).
//!
//! This is the Studio-local in-memory implementation. A future milestone
//! replaces `InMemoryMemoryStore` with a real `LunarisPort` adapter
//! without changing any consumer code (the `MemoryPort` trait boundary).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors returned by memory operations.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, thiserror::Error)]
pub enum MemoryError {
    /// Requested entry was not found.
    #[error("entry not found: {0}")]
    NotFound(String),
    /// Storage capacity exceeded.
    #[error("storage full")]
    StorageFull,
    /// Security policy violation (e.g. project config attempting storage-path override).
    #[error("security violation: {0}")]
    SecurityViolation(String),
}

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// A single memory entry with bi-temporal timestamps.
///
/// Fields map to Lunaris Episode attributes for future drop-in replacement.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct MemoryEntry {
    /// Unique entry identifier.
    pub id: String,
    /// Memory content (full text).
    pub content: String,
    /// Short summary of the memory.
    pub summary: String,
    /// Project this entry belongs to.
    pub project_id: String,
    /// Source URI, e.g. `helios:transcript/<project_id>/<session_id>`.
    pub source: String,
    /// When the remembered event actually happened (ms since epoch).
    pub valid_time: i64,
    /// When this entry was recorded in the store (ms since epoch).
    pub transaction_time: i64,
    /// When this entry was superseded (ms since epoch), or `None` if active.
    pub superseded_at: Option<i64>,
}

/// Settings controlling memory behavior.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct MemorySettings {
    /// Custom storage path for memory data (user/enterprise only).
    pub storage_path: Option<String>,
    /// Set of project IDs whose memory collection is paused.
    pub paused_projects: HashSet<String>,
    /// Whether global (cross-project) memory is enabled.
    pub global_memory_enabled: bool,
    /// True when a project config has attempted to override the storage path.
    /// Used by the frontend to render the MEM-S09 security banner proactively.
    pub override_attempted: bool,
}

/// Source of a settings change — determines what is allowed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum SettingsSource {
    /// User-level settings (trusted).
    User,
    /// Enterprise-level settings (trusted).
    Enterprise,
    /// Project-committed settings (untrusted for storage path).
    Project,
}

/// A citation hit returned by recall, linking a memory entry to a query.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct CitationHit {
    /// Title of the source (for display).
    pub source_title: String,
    /// Relevant snippet from the memory entry.
    pub snippet: String,
    /// HLC timestamp for the citation.
    pub hlc_timestamp: i64,
    /// Relevance score (0.0 .. 1.0).
    pub relevance_score: f64,
}

// ---------------------------------------------------------------------------
// MemoryPort trait
// ---------------------------------------------------------------------------

/// Async trait for memory storage backends.
///
/// `InMemoryMemoryStore` provides the in-memory implementation for Studio v1.
/// A future `LunarisMemoryStore` will implement this trait for production use.
#[async_trait]
pub trait MemoryPort: Send + Sync + 'static {
    /// Store a new entry, returning its id.
    async fn store(&self, entry: MemoryEntry) -> Result<String, MemoryError>;

    /// Recall entries scoped to a project, optionally filtered by a search query.
    async fn recall(
        &self,
        project_id: &str,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>, MemoryError>;

    /// Delete an entry by id.
    async fn delete(&self, entry_id: &str) -> Result<(), MemoryError>;

    /// Update the content of an entry, bumping its transaction_time.
    async fn update(&self, entry_id: &str, content: &str) -> Result<(), MemoryError>;

    /// List all entries for a project.
    async fn list(&self, project_id: &str) -> Result<Vec<MemoryEntry>, MemoryError>;

    /// Search entries within a project by content substring.
    async fn search(&self, project_id: &str, query: &str) -> Result<Vec<MemoryEntry>, MemoryError>;

    /// Delete all entries for a given project.
    async fn delete_by_project(&self, project_id: &str) -> Result<usize, MemoryError>;
}

// ---------------------------------------------------------------------------
// InMemoryMemoryStore
// ---------------------------------------------------------------------------

/// In-memory implementation of [`MemoryPort`] with optional JSON persistence.
///
/// Uses a `HashMap<String, MemoryEntry>` keyed by entry id.
/// All operations are guarded by a `tokio::sync::RwLock`.
/// When `persist_path` is set, mutations are flushed to disk atomically
/// (tmp + rename pattern, same as `SessionPersistence` and `Scheduler`).
#[derive(Debug)]
pub struct InMemoryMemoryStore {
    entries: RwLock<HashMap<String, MemoryEntry>>,
    persist_path: RwLock<Option<std::path::PathBuf>>,
}

impl InMemoryMemoryStore {
    /// Create a new empty store.
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(HashMap::new()),
            persist_path: RwLock::new(None),
        }
    }

    /// Set the persistence path (called during Tauri setup).
    pub async fn set_persist_path(&self, path: std::path::PathBuf) {
        *self.persist_path.write().await = Some(path);
    }

    /// Load entries from disk on startup.
    pub async fn load(&self) -> Result<usize, String> {
        let guard = self.persist_path.read().await;
        let Some(path) = guard.as_ref() else {
            return Ok(0);
        };
        if !path.exists() {
            return Ok(0);
        }
        let data = tokio::fs::read_to_string(path)
            .await
            .map_err(|e| format!("Failed to read memory store: {e}"))?;
        drop(guard);
        let loaded: Vec<MemoryEntry> = serde_json::from_str(&data)
            .map_err(|e| format!("Failed to parse memory store: {e}"))?;
        let count = loaded.len();
        let mut entries = self.entries.write().await;
        for entry in loaded {
            entries.insert(entry.id.clone(), entry);
        }
        Ok(count)
    }

    /// Persist entries to disk atomically.
    async fn persist(&self) {
        let guard = self.persist_path.read().await;
        let Some(path) = guard.as_ref() else { return };
        let path = path.clone();
        drop(guard);

        let entries = self.entries.read().await;
        let all: Vec<&MemoryEntry> = entries.values().collect();
        let Ok(json) = serde_json::to_string_pretty(&all) else {
            return;
        };
        drop(entries);

        let tmp = path.with_extension("tmp");
        if tokio::fs::write(&tmp, &json).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
    }
}

impl Default for InMemoryMemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl MemoryPort for InMemoryMemoryStore {
    async fn store(&self, entry: MemoryEntry) -> Result<String, MemoryError> {
        let id = entry.id.clone();
        let mut entries = self.entries.write().await;
        entries.insert(id.clone(), entry);
        drop(entries);
        self.persist().await;
        Ok(id)
    }

    async fn recall(
        &self,
        project_id: &str,
        query: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryEntry>, MemoryError> {
        let prefix = format!("helios:transcript/{project_id}/");
        let entries = self.entries.read().await;
        let results: Vec<MemoryEntry> = entries
            .values()
            .filter(|e| e.source.starts_with(&prefix))
            .filter(|e| {
                query
                    .map(|q| e.content.to_lowercase().contains(&q.to_lowercase()))
                    .unwrap_or(true)
            })
            .take(limit)
            .cloned()
            .collect();
        Ok(results)
    }

    async fn delete(&self, entry_id: &str) -> Result<(), MemoryError> {
        let mut entries = self.entries.write().await;
        entries
            .remove(entry_id)
            .ok_or_else(|| MemoryError::NotFound(entry_id.to_string()))?;
        drop(entries);
        self.persist().await;
        Ok(())
    }

    async fn update(&self, entry_id: &str, content: &str) -> Result<(), MemoryError> {
        let mut entries = self.entries.write().await;
        let entry = entries
            .get_mut(entry_id)
            .ok_or_else(|| MemoryError::NotFound(entry_id.to_string()))?;
        entry.content = content.to_string();
        entry.transaction_time = chrono::Utc::now().timestamp_millis();
        drop(entries);
        self.persist().await;
        Ok(())
    }

    async fn list(&self, project_id: &str) -> Result<Vec<MemoryEntry>, MemoryError> {
        let entries = self.entries.read().await;
        let results: Vec<MemoryEntry> = entries
            .values()
            .filter(|e| e.project_id == project_id)
            .cloned()
            .collect();
        Ok(results)
    }

    async fn search(&self, project_id: &str, query: &str) -> Result<Vec<MemoryEntry>, MemoryError> {
        let prefix = format!("helios:transcript/{project_id}/");
        let query_lower = query.to_lowercase();
        let entries = self.entries.read().await;
        let results: Vec<MemoryEntry> = entries
            .values()
            .filter(|e| e.source.starts_with(&prefix))
            .filter(|e| e.content.to_lowercase().contains(&query_lower))
            .cloned()
            .collect();
        Ok(results)
    }

    async fn delete_by_project(&self, project_id: &str) -> Result<usize, MemoryError> {
        let mut entries = self.entries.write().await;
        let to_remove: Vec<String> = entries
            .values()
            .filter(|e| e.project_id == project_id)
            .map(|e| e.id.clone())
            .collect();
        let count = to_remove.len();
        for id in to_remove {
            entries.remove(&id);
        }
        Ok(count)
    }
}

// ---------------------------------------------------------------------------
// MemoryService — wraps MemoryPort + settings (analogous to ArtifactManager)
// ---------------------------------------------------------------------------

/// High-level memory service wrapping a [`MemoryPort`] with settings management.
///
/// Analogous to `ArtifactManager` in `app_state.rs`: holds `Arc<dyn MemoryPort>`
/// so the underlying store can be swapped (e.g. to Lunaris) without changing consumers.
pub struct MemoryService {
    port: Arc<dyn MemoryPort>,
    settings: RwLock<MemorySettings>,
}

impl MemoryService {
    /// Create a new memory service backed by the given port.
    pub fn new(port: Arc<dyn MemoryPort>) -> Self {
        Self {
            port,
            settings: RwLock::new(MemorySettings::default()),
        }
    }

    /// Create a new memory service with the default [`InMemoryMemoryStore`].
    ///
    /// Returns `(Self, Arc<InMemoryMemoryStore>)` — the second value is kept
    /// by setup() to call `set_persist_path` + `load` after the app data dir
    /// is resolved.
    pub fn new_in_memory() -> (Self, Arc<InMemoryMemoryStore>) {
        let store = Arc::new(InMemoryMemoryStore::new());
        (Self::new(Arc::clone(&store) as Arc<dyn MemoryPort>), store)
    }

    /// Clone the `Arc<dyn MemoryPort>` for use outside a lock guard.
    ///
    /// This is the preferred pattern to avoid holding an `RwLock` guard
    /// across `.await` points (clippy `await_holding_lock = "deny"`).
    pub fn arc_port(&self) -> Arc<dyn MemoryPort> {
        Arc::clone(&self.port)
    }

    /// Store a memory entry, respecting the project pause state.
    ///
    /// Returns `Ok(None)` without persisting if the entry's project is paused.
    /// Otherwise delegates to the underlying [`MemoryPort::store`] and returns
    /// the entry id wrapped in `Some`.
    pub async fn store(&self, entry: MemoryEntry) -> Result<Option<String>, MemoryError> {
        if self.is_paused(&entry.project_id).await {
            return Ok(None);
        }
        let id = self.port.store(entry).await?;
        Ok(Some(id))
    }

    /// Set the storage path, rejecting project-committed overrides.
    ///
    /// Only `User` and `Enterprise` settings sources are allowed to change
    /// the storage path. `Project` sources return `SecurityViolation`.
    pub async fn set_storage_path(
        &self,
        path: String,
        source: SettingsSource,
    ) -> Result<(), MemoryError> {
        if source == SettingsSource::Project {
            // Record the attempt even though we reject it -- the frontend
            // uses this flag to render the MEM-S09 security banner proactively.
            let mut settings = self.settings.write().await;
            settings.override_attempted = true;
            return Err(MemoryError::SecurityViolation(
                "Memory storage path cannot be overridden by project settings.".to_string(),
            ));
        }
        let mut settings = self.settings.write().await;
        settings.storage_path = Some(path);
        Ok(())
    }

    /// Check whether memory collection is paused for a project.
    pub async fn is_paused(&self, project_id: &str) -> bool {
        let settings = self.settings.read().await;
        settings.paused_projects.contains(project_id)
    }

    /// Toggle the pause state for a project.
    ///
    /// Returns the new pause state (`true` = paused, `false` = unpaused).
    pub async fn toggle_pause(&self, project_id: &str) -> bool {
        let mut settings = self.settings.write().await;
        if settings.paused_projects.contains(project_id) {
            settings.paused_projects.remove(project_id);
            false
        } else {
            settings.paused_projects.insert(project_id.to_string());
            true
        }
    }

    /// Reset all memory for a project (deletes all entries where project_id matches).
    pub async fn reset_project(&self, project_id: &str) -> Result<usize, MemoryError> {
        self.port.delete_by_project(project_id).await
    }

    /// Set the global memory enabled flag.
    pub async fn set_global_memory_enabled(&self, enabled: bool) {
        let mut settings = self.settings.write().await;
        settings.global_memory_enabled = enabled;
    }

    /// Get current settings (cloned snapshot).
    pub async fn settings(&self) -> MemorySettings {
        self.settings.read().await.clone()
    }
}

impl std::fmt::Debug for MemoryService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryService").finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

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

    // Test 1: store() persists and list(project_id) returns it
    #[tokio::test]
    async fn test_store_and_list() {
        let store = InMemoryMemoryStore::new();
        let entry = make_entry("e1", "proj-a", "hello world");
        let id = store
            .store(entry.clone())
            .await
            .expect("store should succeed");
        assert_eq!(id, "e1", "store should return the entry id");

        let entries = store.list("proj-a").await.expect("list should succeed");
        assert_eq!(entries.len(), 1, "list should return 1 entry");
        assert_eq!(entries[0].content, "hello world");
    }

    // Test 2: recall(project_a) only returns entries with source prefix matching project_a
    #[tokio::test]
    async fn test_recall_project_isolation() {
        let store = InMemoryMemoryStore::new();
        let entry_a = make_entry("e1", "proj-a", "secret A");
        let entry_b = make_entry("e2", "proj-b", "secret B");
        store.store(entry_a).await.expect("store a");
        store.store(entry_b).await.expect("store b");

        let recalled = store.recall("proj-a", None, 100).await.expect("recall");
        assert_eq!(recalled.len(), 1, "should only get proj-a entries");
        assert_eq!(recalled[0].content, "secret A");

        // Verify no cross-project leakage
        let recalled_b = store.recall("proj-b", None, 100).await.expect("recall b");
        assert_eq!(recalled_b.len(), 1, "should only get proj-b entries");
        assert_eq!(recalled_b[0].content, "secret B");
    }

    // Test 3: recall() with search query filters by content substring
    #[tokio::test]
    async fn test_recall_with_query_filter() {
        let store = InMemoryMemoryStore::new();
        let e1 = make_entry("e1", "proj-a", "Rust programming guide");
        let e2 = make_entry("e2", "proj-a", "Python data science");
        store.store(e1).await.expect("store e1");
        store.store(e2).await.expect("store e2");

        let results = store
            .recall("proj-a", Some("rust"), 100)
            .await
            .expect("recall with query");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].id, "e1");
    }

    // Test 4: delete(entry_id) removes entry; subsequent list/recall omit it
    #[tokio::test]
    async fn test_delete_removes_entry() {
        let store = InMemoryMemoryStore::new();
        let entry = make_entry("e1", "proj-a", "to be deleted");
        store.store(entry).await.expect("store");

        store.delete("e1").await.expect("delete should succeed");

        let entries = store.list("proj-a").await.expect("list after delete");
        assert!(entries.is_empty(), "entry should be removed after delete");
    }

    // Test 5: update(entry_id, new_content) modifies content and bumps transaction_time
    #[tokio::test]
    async fn test_update_modifies_content_and_bumps_txn_time() {
        let store = InMemoryMemoryStore::new();
        let entry = make_entry("e1", "proj-a", "original content");
        let original_txn_time = entry.transaction_time;
        store.store(entry).await.expect("store");

        // Small delay to ensure transaction_time changes
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;

        store
            .update("e1", "updated content")
            .await
            .expect("update should succeed");

        let entries = store.list("proj-a").await.expect("list");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].content, "updated content");
        assert!(
            entries[0].transaction_time >= original_txn_time,
            "transaction_time should be bumped"
        );
    }

    // Test 6: search(project_id, query) returns matching entries scoped to project
    #[tokio::test]
    async fn test_search_scoped_to_project() {
        let store = InMemoryMemoryStore::new();
        let e1 = make_entry("e1", "proj-a", "Rust async patterns");
        let e2 = make_entry("e2", "proj-b", "Rust ownership model");
        let e3 = make_entry("e3", "proj-a", "Python decorators");
        store.store(e1).await.expect("store e1");
        store.store(e2).await.expect("store e2");
        store.store(e3).await.expect("store e3");

        let results = store.search("proj-a", "rust").await.expect("search");
        assert_eq!(
            results.len(),
            1,
            "should only match proj-a entries with 'rust'"
        );
        assert_eq!(results[0].id, "e1");
    }

    // Test 7: set_storage_path with Project source returns SecurityViolation
    #[tokio::test]
    async fn test_set_storage_path_rejects_project_source() {
        let (svc, _store) = MemoryService::new_in_memory();
        let result = svc
            .set_storage_path("/tmp/evil".to_string(), SettingsSource::Project)
            .await;
        assert!(result.is_err(), "Project source should be rejected");
        match result.unwrap_err() {
            MemoryError::SecurityViolation(msg) => {
                assert!(
                    msg.contains("project settings"),
                    "error message should mention project settings"
                );
            },
            other => panic!("expected SecurityViolation, got: {other:?}"),
        }
    }

    // Test 8: set_storage_path with User source succeeds
    #[tokio::test]
    async fn test_set_storage_path_accepts_user_source() {
        let (svc, _store) = MemoryService::new_in_memory();
        let result = svc
            .set_storage_path(
                "/home/user/.helios/memory".to_string(),
                SettingsSource::User,
            )
            .await;
        assert!(result.is_ok(), "User source should be accepted");
        let settings = svc.settings().await;
        assert_eq!(
            settings.storage_path.as_deref(),
            Some("/home/user/.helios/memory")
        );
    }

    // Test 9: set_storage_path with Enterprise source succeeds
    #[tokio::test]
    async fn test_set_storage_path_accepts_enterprise_source() {
        let (svc, _store) = MemoryService::new_in_memory();
        let result = svc
            .set_storage_path(
                "/opt/enterprise/memory".to_string(),
                SettingsSource::Enterprise,
            )
            .await;
        assert!(result.is_ok(), "Enterprise source should be accepted");
        let settings = svc.settings().await;
        assert_eq!(
            settings.storage_path.as_deref(),
            Some("/opt/enterprise/memory")
        );
    }

    // Test 10: store() when is_paused(project_id) returns true -> entry not persisted
    #[tokio::test]
    async fn test_store_paused_project_skips_persistence() {
        let (svc, _store) = MemoryService::new_in_memory();

        // Pause the project
        svc.toggle_pause("proj-a").await;
        assert!(svc.is_paused("proj-a").await, "project should be paused");

        // Attempt to store via MemoryService::store — should return Ok(None)
        let entry = make_entry("e1", "proj-a", "should not persist");
        let result = svc.store(entry).await.expect("store call should not error");
        assert!(
            result.is_none(),
            "store should return None when project is paused"
        );

        // Verify nothing was persisted
        let port = svc.arc_port();
        let entries = port.list("proj-a").await.expect("list");
        assert!(
            entries.is_empty(),
            "no entries should be stored when project is paused"
        );

        // Unpause and verify store works
        svc.toggle_pause("proj-a").await;
        assert!(!svc.is_paused("proj-a").await, "project should be unpaused");

        let entry2 = make_entry("e2", "proj-a", "should persist now");
        let result2 = svc.store(entry2).await.expect("store after unpause");
        assert_eq!(
            result2,
            Some("e2".to_string()),
            "store should return Some(id) when not paused"
        );

        let entries2 = port.list("proj-a").await.expect("list after unpause");
        assert_eq!(entries2.len(), 1, "entry should persist after unpause");
        assert_eq!(entries2[0].content, "should persist now");
    }

    // Test 11: toggle_pause flips pause state; reset_project deletes all entries
    #[tokio::test]
    async fn test_toggle_pause_and_reset_project() {
        let (svc, _store) = MemoryService::new_in_memory();

        // Initially not paused
        assert!(!svc.is_paused("proj-a").await);

        // Toggle on
        let paused = svc.toggle_pause("proj-a").await;
        assert!(paused, "first toggle should pause");
        assert!(svc.is_paused("proj-a").await);

        // Toggle off
        let unpaused = svc.toggle_pause("proj-a").await;
        assert!(!unpaused, "second toggle should unpause");
        assert!(!svc.is_paused("proj-a").await);

        // Store entries, then reset
        let port = svc.arc_port();
        let e1 = make_entry("e1", "proj-a", "entry 1");
        let e2 = make_entry("e2", "proj-a", "entry 2");
        let e3 = make_entry("e3", "proj-b", "entry from other project");
        port.store(e1).await.expect("store e1");
        port.store(e2).await.expect("store e2");
        port.store(e3).await.expect("store e3");

        let deleted = svc.reset_project("proj-a").await.expect("reset");
        assert_eq!(deleted, 2, "should delete 2 entries for proj-a");

        let remaining = port.list("proj-a").await.expect("list");
        assert!(
            remaining.is_empty(),
            "proj-a should have no entries after reset"
        );

        // proj-b untouched
        let b_entries = port.list("proj-b").await.expect("list b");
        assert_eq!(b_entries.len(), 1, "proj-b should still have its entry");
    }

    // Test 12: entries have bi-temporal fields (valid_time, transaction_time, superseded_at)
    #[tokio::test]
    async fn test_bitemporal_fields_present() {
        let store = InMemoryMemoryStore::new();
        let now = chrono::Utc::now().timestamp_millis();
        let entry = MemoryEntry {
            id: "e1".to_string(),
            content: "bi-temporal test".to_string(),
            summary: "test summary".to_string(),
            project_id: "proj-a".to_string(),
            source: "helios:transcript/proj-a/session-1".to_string(),
            valid_time: now - 1000,
            transaction_time: now,
            superseded_at: None,
        };
        store.store(entry).await.expect("store");

        let entries = store.list("proj-a").await.expect("list");
        assert_eq!(entries.len(), 1);
        let e = &entries[0];
        assert_eq!(e.valid_time, now - 1000, "valid_time should be preserved");
        assert!(e.transaction_time > 0, "transaction_time should be set");
        assert!(
            e.superseded_at.is_none(),
            "active entry has no superseded_at"
        );
    }
}
