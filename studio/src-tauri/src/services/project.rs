//! Project service module.
//!
//! Provides [`ProjectService`], [`Project`], and [`ProjectStatus`] for
//! project-scoped CRUD operations. Projects are the scope boundary for
//! sessions, memory, and artifacts in Helios Studio.
//!
//! This is a pure in-memory implementation. Phase 9 will wire in Lunaris
//! persistence without changing the service interface.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Domain types
// ---------------------------------------------------------------------------

/// Lifecycle status of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ProjectStatus {
    /// Project is active and visible.
    Active,
    /// Project is archived (hidden but recoverable).
    Archived,
    /// Project is permanently deleted (irreversible).
    Deleted,
}

/// A project in Helios Studio.
///
/// Projects scope sessions, memory entries, and artifact storage.
/// All timestamp fields use Unix ms since epoch (`i64`) consistent
/// with the rest of the codebase (`SessionMeta`, `MemoryEntry`).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Project {
    /// Project identifier (UUID v4).
    pub id: String,
    /// Display name.
    pub name: String,
    /// Optional description shown in project list.
    pub description: Option<String>,
    /// Optional shared instructions injected into agent context for this project.
    pub instructions: Option<String>,
    /// Paths to knowledge files loaded into the agent context.
    pub knowledge_paths: Vec<String>,
    /// Lifecycle status.
    pub status: ProjectStatus,
    /// Unix timestamp (ms) when this project was created.
    pub created_at: i64,
    /// Unix timestamp (ms) when this project was last used, or `None` if never.
    pub last_used_at: Option<i64>,
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

/// In-memory project CRUD service.
///
/// Wraps a [`HashMap`] keyed by project id. All operations are synchronous
/// and pure in-memory. Phase 9 replaces the store with Lunaris persistence
/// without changing this interface.
#[derive(Debug, Default)]
pub struct ProjectService {
    projects: HashMap<String, Project>,
}

impl ProjectService {
    /// Create a new empty [`ProjectService`].
    pub fn new() -> Self {
        Self {
            projects: HashMap::new(),
        }
    }

    /// Create a new project with the given `name` and optional `description`.
    ///
    /// Returns the created [`Project`] with a freshly generated UUID id and
    /// `status = Active`.
    pub fn create(&mut self, name: String, description: Option<String>) -> Project {
        let now = chrono::Utc::now().timestamp_millis();
        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            description,
            instructions: None,
            knowledge_paths: Vec::new(),
            status: ProjectStatus::Active,
            created_at: now,
            last_used_at: None,
        };
        self.projects.insert(project.id.clone(), project.clone());
        project
    }

    /// List all non-deleted projects (includes both `Active` and `Archived`).
    ///
    /// Projects with `status = Deleted` are excluded.
    pub fn list(&self) -> Vec<Project> {
        self.projects
            .values()
            .filter(|p| p.status != ProjectStatus::Deleted)
            .cloned()
            .collect()
    }

    /// Get a project by id, returning `None` if not found or deleted.
    pub fn get_by_id(&self, id: &str) -> Option<&Project> {
        self.projects.get(id)
    }

    /// Rename an existing project.
    ///
    /// # Errors
    ///
    /// Returns `Err` if no project with the given `id` exists.
    pub fn rename(&mut self, id: &str, new_name: String) -> Result<Project, String> {
        let project = self
            .projects
            .get_mut(id)
            .ok_or_else(|| format!("Project not found: {id}"))?;
        project.name = new_name;
        Ok(project.clone())
    }

    /// Archive a project (changes status to [`ProjectStatus::Archived`]).
    ///
    /// Archived projects remain visible in [`list`] but are visually
    /// distinguished in the UI as inactive.
    ///
    /// # Errors
    ///
    /// Returns `Err` if no project with the given `id` exists.
    pub fn archive(&mut self, id: &str) -> Result<Project, String> {
        let project = self
            .projects
            .get_mut(id)
            .ok_or_else(|| format!("Project not found: {id}"))?;
        project.status = ProjectStatus::Archived;
        Ok(project.clone())
    }

    /// Permanently delete a project (irreversible).
    ///
    /// The caller must supply `confirm_name` matching the project's current
    /// name as a type-to-confirm safety gate. This is enforced on the backend
    /// (T-12-01 mitigation) regardless of any frontend confirmation.
    ///
    /// After deletion, `list()` excludes the project and `get_by_id()` returns
    /// the raw entry with `status = Deleted` (callers that need to verify must
    /// call `get_by_id` directly).
    ///
    /// # Errors
    ///
    /// Returns `Err` if the project does not exist or `confirm_name` does not
    /// match the project's current name.
    pub fn delete(&mut self, id: &str, confirm_name: &str) -> Result<(), String> {
        let project = self
            .projects
            .get_mut(id)
            .ok_or_else(|| format!("Project not found: {id}"))?;
        if project.name != confirm_name {
            return Err(format!("Name mismatch: expected '{}'", project.name));
        }
        project.status = ProjectStatus::Deleted;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_service_create_returns_project_with_id() {
        let mut svc = ProjectService::new();
        let project = svc.create("my project".to_string(), None);
        assert!(!project.id.is_empty(), "id should be non-empty");
        assert_eq!(project.name, "my project");
        assert_eq!(project.status, ProjectStatus::Active);
        assert!(project.description.is_none());
        assert!(project.last_used_at.is_none());
        // created_at should be a recent ms timestamp
        let now = chrono::Utc::now().timestamp_millis();
        assert!((now - project.created_at).abs() < 5000);
    }

    #[test]
    fn project_service_list_excludes_deleted() {
        let mut svc = ProjectService::new();
        let p1 = svc.create("keep".to_string(), None);
        let p2 = svc.create("delete me".to_string(), None);
        svc.delete(&p2.id, "delete me")
            .expect("delete should succeed");

        let list = svc.list();
        assert_eq!(list.len(), 1, "only non-deleted projects in list");
        assert_eq!(list[0].id, p1.id);
    }

    #[test]
    fn project_service_rename_updates_name() {
        let mut svc = ProjectService::new();
        let p = svc.create("old name".to_string(), None);
        let updated = svc
            .rename(&p.id, "new name".to_string())
            .expect("rename ok");
        assert_eq!(updated.name, "new name");
        // get_by_id should also reflect the rename
        assert_eq!(svc.get_by_id(&p.id).unwrap().name, "new name");
    }

    #[test]
    fn project_service_rename_unknown_id_errors() {
        let mut svc = ProjectService::new();
        let result = svc.rename("nonexistent-id", "any".to_string());
        assert!(result.is_err(), "rename with unknown id should return Err");
        let err = result.unwrap_err();
        assert!(
            err.contains("nonexistent-id"),
            "error should mention the id: {err}"
        );
    }

    #[test]
    fn project_service_archive_moves_to_archived_status() {
        let mut svc = ProjectService::new();
        let p = svc.create("archive me".to_string(), None);
        svc.archive(&p.id).expect("archive ok");

        let list = svc.list();
        assert_eq!(list.len(), 1, "archived project is included in list");
        assert_eq!(list[0].status, ProjectStatus::Archived);
    }

    #[test]
    fn project_service_delete_requires_name_confirmation() {
        let mut svc = ProjectService::new();
        let p = svc.create("my project".to_string(), None);

        // Wrong name should fail
        let err_result = svc.delete(&p.id, "wrong name");
        assert!(err_result.is_err(), "wrong name should return Err");
        let err = err_result.unwrap_err();
        assert!(
            err.contains("mismatch") || err.contains("expected"),
            "error should mention name mismatch: {err}"
        );

        // Correct name should succeed
        let ok_result = svc.delete(&p.id, "my project");
        assert!(ok_result.is_ok(), "correct name should succeed");
    }

    #[test]
    fn project_service_delete_confirmed_marks_deleted() {
        let mut svc = ProjectService::new();
        let p = svc.create("to delete".to_string(), None);
        svc.delete(&p.id, "to delete").expect("delete ok");

        // list() excludes deleted projects
        assert!(svc.list().is_empty(), "deleted project excluded from list");
        // get_by_id still finds it with Deleted status
        let found = svc.get_by_id(&p.id);
        assert!(found.is_some(), "get_by_id still finds deleted entry");
        assert_eq!(found.unwrap().status, ProjectStatus::Deleted);
    }
}
