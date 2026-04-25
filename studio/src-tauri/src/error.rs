//! Application error types for IPC serialisation.

use serde::Serialize;

/// Application-level error that serialises cleanly for Tauri IPC.
///
/// Currently only the `Internal` variant is wired. Additional variants
/// (e.g., `SessionNotFound`, `ToolDenied`) will be added in Phase 3+.
#[derive(Debug, thiserror::Error, Serialize)]
pub enum AppError {
    /// Generic internal error.
    #[error("Internal error: {0}")]
    Internal(String),
}

// Tauri requires `Into<tauri::ipc::InvokeError>` for command results.
// The Serialize derive handles this automatically in Tauri 2.
