//! Application error types for IPC serialisation.

use serde::Serialize;

/// Application-level error that serialises cleanly for Tauri IPC.
///
/// Scaffolded for Plan 02-02 IPC commands; not yet referenced in `lib.rs`.
#[derive(Debug, thiserror::Error, Serialize)]
#[expect(
    dead_code,
    reason = "Wired in Plan 02-02 when IPC commands return Result<_, AppError>"
)]
pub enum AppError {
    /// Generic internal error.
    #[error("Internal error: {0}")]
    Internal(String),
}

// Tauri requires `Into<tauri::ipc::InvokeError>` for command results.
// The Serialize derive handles this automatically in Tauri 2.
