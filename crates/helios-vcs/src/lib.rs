#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-vcs` — byte-level artifact versioning with the [`ArtifactStore`]
//! trait and supporting domain types.
//!
//! This crate defines the storage contract for artifact versioning. The
//! gitoxide-backed implementation (`GixArtifactStore`) arrives in Task 2;
//! this scaffold ships the trait, types, and error enum so downstream crates
//! can depend on the interface immediately.
//!
//! # Crate layout
//!
//! - [`error`] — [`VcsError`] enum covering all failure modes.
//! - [`types`] — [`VersionRef`], [`DiffPlan`], [`DiffHunk`].
//! - [`store`] — [`ArtifactStore`] async trait (3 methods).

pub mod blame;
pub mod branch;
pub mod diff;
pub mod error;
pub mod gix_store;
pub mod intel;
pub mod join;
pub mod log;
pub mod restore;
pub mod store;
pub mod types;
pub mod vcs_bridge;

pub use blame::{BlameLine, blame_artifact};
pub use branch::{create_branch, delete_branch, list_branches};
pub use error::{VcsError, VcsResult};
pub use gix_store::GixArtifactStore;
pub use intel::{IntelScanner, LanguageStat, ProjectRepoIntel};
pub use join::{EnrichedVersion, enrich_versions, version_key};
pub use log::artifact_log;
pub use restore::{apply_hunks, restore_to_version};
pub use store::ArtifactStore;
pub use types::{DiffHunk, DiffPlan, VersionRef};
pub use vcs_bridge::fill_ast_tags;

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that `ArtifactStore` is object-safe — `Box<dyn ArtifactStore>`
    /// must compile. This is a compile-time check; the test body is trivial.
    #[test]
    fn test_artifact_store_trait_is_object_safe() {
        fn _assert_object_safe(_: &dyn ArtifactStore) {}
        // If this compiles, the trait is object-safe.
    }
}
