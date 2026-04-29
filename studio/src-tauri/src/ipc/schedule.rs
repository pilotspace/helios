//! IPC commands for the backend task scheduler (GAP-B2) and recurring
//! cron schedule management (T6, Phase 19).

use crate::app_state::AppState;
use crate::services::recurring_scheduler::{RecurringScheduleEntry, RecurringSchedulerError};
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
pub async fn schedule_clear_completed(state: tauri::State<'_, AppState>) -> Result<(), String> {
    state.scheduler.clear_completed().await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Recurring schedule commands (T6 — Phase 19)
// ---------------------------------------------------------------------------

/// Add a new recurring cron schedule.
///
/// Validates the cron expression (5-field standard or @alias) and persists
/// to `~/.helios/schedules.toml`. The daemon picks up the new schedule on
/// its next check cycle.
///
/// # Errors
///
/// Returns `Err(RecurringSchedulerError)` on invalid cron or storage failure.
#[tauri::command]
#[specta::specta]
pub async fn schedule_add_recurring(
    prompt: String,
    cron: String,
    session_id: Option<String>,
    project_id: Option<String>,
    state: tauri::State<'_, AppState>,
) -> Result<RecurringScheduleEntry, RecurringSchedulerError> {
    state
        .recurring_scheduler
        .add(prompt, cron, session_id, project_id)
        .await
}

/// List all recurring cron schedules.
///
/// # Errors
///
/// Returns `Err(RecurringSchedulerError)` on storage failure (practically
/// unreachable for the list operation).
#[tauri::command]
#[specta::specta]
pub async fn schedule_list_recurring(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<RecurringScheduleEntry>, RecurringSchedulerError> {
    Ok(state.recurring_scheduler.list().await)
}

/// Cancel (remove) a recurring schedule by ID.
///
/// # Errors
///
/// Returns `Err(RecurringSchedulerError::NotFound)` if the ID is unknown.
#[tauri::command]
#[specta::specta]
pub async fn schedule_cancel_recurring(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), RecurringSchedulerError> {
    state.recurring_scheduler.cancel(&id).await
}

/// Trigger a recurring schedule to run immediately (override next fire time).
///
/// Sets the schedule's `last_fired` to Unix epoch, making it immediately
/// due on the daemon's next check cycle (within 60s max).
///
/// # Errors
///
/// Returns `Err(RecurringSchedulerError::NotFound)` if the ID is unknown.
#[tauri::command]
#[specta::specta]
pub async fn schedule_run_now(
    id: String,
    state: tauri::State<'_, AppState>,
) -> Result<(), RecurringSchedulerError> {
    state.recurring_scheduler.run_now(&id).await
}
