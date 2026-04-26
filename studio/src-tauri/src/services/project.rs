//! Project service module.
//!
//! Provides [`ProjectService`], [`Project`], and [`ProjectStatus`] for
//! project-scoped CRUD operations. Projects are the scope boundary for
//! sessions, memory, and artifacts in Helios Studio.
//!
//! This is a pure in-memory implementation. Phase 9 will wire in Lunaris
//! persistence without changing the service interface.

// NOTE: This file contains only the test skeletons (RED phase).
// Implementation follows in the GREEN phase.

#[cfg(test)]
mod tests {
    // These tests will fail until the types and service are implemented.

    #[test]
    fn project_service_create_returns_project_with_id() {
        todo!("RED: ProjectService, Project, ProjectStatus not yet defined")
    }

    #[test]
    fn project_service_list_excludes_deleted() {
        todo!("RED: ProjectService not yet defined")
    }

    #[test]
    fn project_service_rename_updates_name() {
        todo!("RED: ProjectService not yet defined")
    }

    #[test]
    fn project_service_rename_unknown_id_errors() {
        todo!("RED: ProjectService not yet defined")
    }

    #[test]
    fn project_service_archive_moves_to_archived_status() {
        todo!("RED: ProjectService not yet defined")
    }

    #[test]
    fn project_service_delete_requires_name_confirmation() {
        todo!("RED: ProjectService not yet defined")
    }

    #[test]
    fn project_service_delete_confirmed_marks_deleted() {
        todo!("RED: ProjectService not yet defined")
    }
}
