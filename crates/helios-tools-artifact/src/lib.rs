#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-tools-artifact` — artifact CRUD as Helios tools, backed by MVCC storage.
//!
//! Provides domain types (`Artifact`, `ArtifactVersion`, `ArtifactKind`),
//! the `ArtifactPort` storage trait, an `InMemoryArtifactStore` reference
//! implementation, a line-level diff engine, and JSON Schema constants for
//! the 5 artifact tools (create, update, get, list, diff).
//!
//! Wave 2 plans (06-02 through 06-05) implement the individual tool bodies
//! in the `tools` submodules.

pub mod diff;
pub mod port;
pub mod schema;
pub mod store;
pub mod tools;
pub mod types;

// Re-exports for ergonomic downstream use.
pub use port::ArtifactPort;
pub use store::InMemoryArtifactStore;
pub use types::{
    Artifact, ArtifactId, ArtifactKind, ArtifactSummary, ArtifactVersion, CreatedBy, DiffHunk,
    DiffOp, VersionId,
};
