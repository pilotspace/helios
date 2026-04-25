//! Health-check IPC command.
//!
//! Proves that the IPC bridge and [`crate::app_state::AppState`]
//! Tauri managed state access work end-to-end. Used by the frontend
//! validation page added in Plan 02-02.

use crate::app_state::AppState;

/// Health check — proves IPC and AppState access work.
///
/// Acquires a read lock on `sessions` to verify the managed state is
/// accessible from an IPC command, then returns a confirmation string.
///
/// # Errors
///
/// Returns `Err(String)` if the state lock is poisoned (should not
/// happen in practice since we use `tokio::sync::RwLock`).
#[tauri::command]
#[specta::specta]
pub async fn health_check(state: tauri::State<'_, AppState>) -> Result<String, String> {
    // Acquire a read lock to verify AppState access works.
    let _sessions = state.sessions.read().await;
    Ok("Helios Studio backend is healthy".to_string())
}

#[cfg(test)]
mod tests {
    /// Compile-time check: health_check is annotated correctly.
    /// The actual async behaviour is validated via integration test
    /// (requires a running Tauri app or mock state injection).
    #[test]
    fn test_health_check_module_compiles() {
        // If this file compiles, the #[tauri::command] + #[specta::specta]
        // annotations are syntactically correct.
    }
}
