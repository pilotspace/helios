//! Tauri IPC command handlers.
//!
//! All frontend-callable commands are registered here.
//! Phase 2 ships health-check + streaming demo commands.
//! Real session, artifact, and model commands are added in their
//! respective phases (3, 5, 6, 10, 11).

pub mod agent;
pub mod artifact;
pub mod extensibility;
pub mod health;
pub mod mcp;
pub mod memory;
pub mod model;
pub mod repo_intel;
pub mod schedule;
pub mod session;
pub mod workspace;
