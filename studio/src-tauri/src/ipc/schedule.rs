//! IPC commands for the backend task scheduler (GAP-B2).

use crate::app_state::AppState;
use crate::services::scheduler::ScheduledTaskResponse;

/// Add a new scheduled task.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn schedule_add(
    prompt: String,
    scheduled_at: i64,
    session_id: Option<String>,
    project_id: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<ScheduledTaskResponse, String> {
    Ok(state
        .scheduler
        .add_task(prompt, scheduled_at, session_id, project_id)
        .await)
}

/// List all scheduled tasks.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn schedule_list(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<ScheduledTaskResponse>, String> {
    Ok(state.scheduler.list_tasks().await)
}

/// Cancel a scheduled task by ID.
///
/// # Errors
///
/// Returns `Err(String)` if the task ID is not found.
#[tauri::command]
#[specta::specta]
pub async fn schedule_cancel(
    task_id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.scheduler.cancel_task(&task_id).await
}

/// Clear all completed and failed tasks.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn schedule_clear_completed(
    state: tauri::State<'_, AppState>,
) -> Result<(), String> {
    state.scheduler.clear_completed().await;
    Ok(())
}
