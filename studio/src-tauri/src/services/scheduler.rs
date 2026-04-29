//! Backend scheduler service — fires scheduled tasks reliably even when
//! the webview is minimized.
//!
//! Replaces the frontend `setInterval(30s)` approach which is throttled
//! by the browser when the window loses focus. Uses `tokio::time::interval`
//! on the Tauri async runtime.
//!
//! Tasks are persisted to `{app_data_dir}/schedules.json` using atomic
//! writes (same pattern as `SessionPersistence`).

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

/// Status of a scheduled task.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleStatus {
    /// Waiting to fire.
    Pending,
    /// Currently executing.
    Running,
    /// Completed successfully.
    Completed,
    /// Failed with an error.
    Failed,
}

/// A single scheduled task.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ScheduledTask {
    /// Unique task identifier.
    pub id: String,
    /// The prompt to send when the task fires.
    pub prompt: String,
    /// Unix ms timestamp when the task should fire.
    pub scheduled_at: i64,
    /// Unix ms timestamp when the task was created.
    pub created_at: i64,
    /// Current execution status.
    pub status: ScheduleStatus,
    /// Session ID to resume before sending (thread context preservation).
    pub session_id: Option<String>,
    /// Project ID for memory recall context.
    pub project_id: Option<String>,
    /// Result summary after execution.
    pub result: Option<String>,
}

/// Response type for IPC.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ScheduledTaskResponse {
    /// Task identifier.
    pub id: String,
    /// The prompt text.
    pub prompt: String,
    /// Unix ms when scheduled to fire.
    pub scheduled_at: i64,
    /// Unix ms when created.
    pub created_at: i64,
    /// Current status.
    pub status: String,
    /// Session ID for thread context.
    pub session_id: Option<String>,
    /// Project ID for memory context.
    pub project_id: Option<String>,
    /// Result summary.
    pub result: Option<String>,
}

impl From<&ScheduledTask> for ScheduledTaskResponse {
    fn from(task: &ScheduledTask) -> Self {
        Self {
            id: task.id.clone(),
            prompt: task.prompt.clone(),
            scheduled_at: task.scheduled_at,
            created_at: task.created_at,
            status: match task.status {
                ScheduleStatus::Pending => "pending".to_string(),
                ScheduleStatus::Running => "running".to_string(),
                ScheduleStatus::Completed => "completed".to_string(),
                ScheduleStatus::Failed => "failed".to_string(),
            },
            session_id: task.session_id.clone(),
            project_id: task.project_id.clone(),
            result: task.result.clone(),
        }
    }
}

/// Backend scheduler managing scheduled task persistence and execution.
#[derive(Debug)]
pub struct Scheduler {
    tasks: Arc<RwLock<Vec<ScheduledTask>>>,
    persist_path: RwLock<Option<PathBuf>>,
}

impl Scheduler {
    /// Create a new scheduler with optional file persistence.
    pub fn new(persist_path: Option<PathBuf>) -> Self {
        Self {
            tasks: Arc::new(RwLock::new(Vec::new())),
            persist_path: RwLock::new(persist_path),
        }
    }

    /// Set the persist path after construction (called during Tauri setup).
    pub async fn set_persist_path(&self, path: PathBuf) {
        *self.persist_path.write().await = Some(path);
    }

    /// Load tasks from disk on startup.
    pub async fn load(&self) -> Result<(), String> {
        let guard = self.persist_path.read().await;
        let Some(path) = guard.as_ref() else {
            return Ok(());
        };
        if !path.exists() {
            return Ok(());
        }
        let data = tokio::fs::read_to_string(path)
            .await
            .map_err(|e| format!("Failed to read schedules: {e}"))?;
        drop(guard);
        let tasks: Vec<ScheduledTask> =
            serde_json::from_str(&data).map_err(|e| format!("Failed to parse schedules: {e}"))?;
        *self.tasks.write().await = tasks;
        Ok(())
    }

    /// Persist tasks to disk atomically.
    async fn persist(&self) -> Result<(), String> {
        let guard = self.persist_path.read().await;
        let Some(path) = guard.as_ref() else {
            return Ok(());
        };
        let path = path.clone();
        drop(guard);
        let tasks = self.tasks.read().await;
        let json = serde_json::to_string_pretty(&*tasks)
            .map_err(|e| format!("Failed to serialize schedules: {e}"))?;
        let tmp = path.with_extension("tmp");
        tokio::fs::write(&tmp, &json)
            .await
            .map_err(|e| format!("Failed to write schedules: {e}"))?;
        tokio::fs::rename(&tmp, &path)
            .await
            .map_err(|e| format!("Failed to rename schedules: {e}"))?;
        Ok(())
    }

    /// Add a new scheduled task.
    pub async fn add_task(
        &self,
        prompt: String,
        scheduled_at: i64,
        session_id: Option<String>,
        project_id: Option<String>,
    ) -> ScheduledTaskResponse {
        let task = ScheduledTask {
            id: format!("sched_{}", uuid::Uuid::new_v4()),
            prompt,
            scheduled_at,
            created_at: Utc::now().timestamp_millis(),
            status: ScheduleStatus::Pending,
            session_id,
            project_id,
            result: None,
        };
        let response = ScheduledTaskResponse::from(&task);
        self.tasks.write().await.push(task);
        let _ = self.persist().await;
        response
    }

    /// List all tasks.
    pub async fn list_tasks(&self) -> Vec<ScheduledTaskResponse> {
        self.tasks
            .read()
            .await
            .iter()
            .map(ScheduledTaskResponse::from)
            .collect()
    }

    /// Cancel (remove) a task by ID.
    pub async fn cancel_task(&self, task_id: &str) -> Result<(), String> {
        let mut tasks = self.tasks.write().await;
        let idx = tasks
            .iter()
            .position(|t| t.id == task_id)
            .ok_or_else(|| format!("Task {task_id} not found"))?;
        tasks.remove(idx);
        drop(tasks);
        let _ = self.persist().await;
        Ok(())
    }

    /// Get tasks that are due for execution.
    pub async fn get_due_tasks(&self) -> Vec<ScheduledTask> {
        let now = Utc::now().timestamp_millis();
        self.tasks
            .read()
            .await
            .iter()
            .filter(|t| t.status == ScheduleStatus::Pending && t.scheduled_at <= now)
            .cloned()
            .collect()
    }

    /// Update a task's status and optional result.
    pub async fn update_status(
        &self,
        task_id: &str,
        status: ScheduleStatus,
        result: Option<String>,
    ) {
        let mut tasks = self.tasks.write().await;
        if let Some(task) = tasks.iter_mut().find(|t| t.id == task_id) {
            task.status = status;
            task.result = result;
        }
        drop(tasks);
        let _ = self.persist().await;
    }

    /// Clear completed and failed tasks.
    pub async fn clear_completed(&self) {
        let mut tasks = self.tasks.write().await;
        tasks
            .retain(|t| t.status == ScheduleStatus::Pending || t.status == ScheduleStatus::Running);
        drop(tasks);
        let _ = self.persist().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_add_and_list_tasks() {
        let scheduler = Scheduler::new(None);
        let resp = scheduler
            .add_task("test prompt".into(), 1000, None, None)
            .await;
        assert!(resp.id.starts_with("sched_"));
        assert_eq!(resp.prompt, "test prompt");
        assert_eq!(resp.status, "pending");

        let list = scheduler.list_tasks().await;
        assert_eq!(list.len(), 1);
    }

    #[tokio::test]
    async fn test_cancel_task() {
        let scheduler = Scheduler::new(None);
        let resp = scheduler
            .add_task("to cancel".into(), 1000, None, None)
            .await;
        scheduler.cancel_task(&resp.id).await.unwrap();
        assert!(scheduler.list_tasks().await.is_empty());
    }

    #[tokio::test]
    async fn test_cancel_nonexistent_returns_error() {
        let scheduler = Scheduler::new(None);
        let result = scheduler.cancel_task("nope").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_get_due_tasks() {
        let scheduler = Scheduler::new(None);
        let past = Utc::now().timestamp_millis() - 1000;
        let future = Utc::now().timestamp_millis() + 60_000;

        scheduler.add_task("due".into(), past, None, None).await;
        scheduler
            .add_task("not due".into(), future, None, None)
            .await;

        let due = scheduler.get_due_tasks().await;
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].prompt, "due");
    }

    #[tokio::test]
    async fn test_update_status() {
        let scheduler = Scheduler::new(None);
        let resp = scheduler.add_task("task".into(), 1000, None, None).await;

        scheduler
            .update_status(&resp.id, ScheduleStatus::Completed, Some("done".into()))
            .await;

        let list = scheduler.list_tasks().await;
        assert_eq!(list[0].status, "completed");
        assert_eq!(list[0].result.as_deref(), Some("done"));
    }

    #[tokio::test]
    async fn test_clear_completed() {
        let scheduler = Scheduler::new(None);
        let resp = scheduler.add_task("task".into(), 1000, None, None).await;
        scheduler
            .update_status(&resp.id, ScheduleStatus::Completed, None)
            .await;
        scheduler
            .add_task("pending".into(), 9999999999999, None, None)
            .await;

        scheduler.clear_completed().await;
        let list = scheduler.list_tasks().await;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].prompt, "pending");
    }
}
