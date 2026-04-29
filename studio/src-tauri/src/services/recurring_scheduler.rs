//! Recurring schedule management service for Helios Studio.
//!
//! Bridges the Studio UI to the helios-daemon recurring schedule store
//! (`~/.helios/schedules.toml`). Provides CRUD operations for
//! [`RecurringScheduleEntry`] with cron validation, TOML persistence,
//! and a "run now" override that fires a schedule immediately via the
//! daemon IPC socket.
//!
//! # Relationship to one-shot Scheduler
//!
//! The existing [`crate::services::scheduler::Scheduler`] handles one-shot
//! timestamp tasks (GAP-B2). This service handles recurring cron schedules
//! (T6, Phase 19). They share no state.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;
use thiserror::Error;
use tokio::sync::RwLock;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from recurring schedule operations.
#[derive(Debug, Error, Serialize, Clone, specta::Type)]
pub enum RecurringSchedulerError {
    /// Cron expression is invalid.
    #[error("invalid cron expression: {0}")]
    BadCron(String),
    /// Schedule ID not found.
    #[error("schedule not found: {0}")]
    NotFound(String),
    /// I/O or serialization error.
    #[error("storage error: {0}")]
    Storage(String),
    /// Home directory not available.
    #[error("home directory not available")]
    NoHome,
}

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// A single recurring schedule entry (cron-driven).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, PartialEq)]
pub struct RecurringScheduleEntry {
    /// Unique identifier (`sched_<uuid>`).
    pub id: String,
    /// Human-readable prompt to execute on each fire.
    pub prompt: String,
    /// Standard 5-field cron expression (already expanded from aliases).
    pub cron: String,
    /// Whether this schedule is active.
    pub enabled: bool,
    /// Unix ms when the schedule was created.
    pub created_at: i64,
    /// Unix ms of the last successful fire (null if never fired).
    pub last_fired: Option<i64>,
    /// Result summary from the last execution.
    pub last_result: Option<String>,
    /// Optional session ID for thread-context preservation.
    pub session_id: Option<String>,
    /// Optional project ID for memory recall.
    pub project_id: Option<String>,
}

// TOML file envelope — mirrors helios_daemon::scheduler::ScheduleFile.
#[derive(Debug, Default, Serialize, Deserialize)]
struct ScheduleFile {
    #[serde(default)]
    schedules: Vec<RecurringScheduleEntry>,
}

// ---------------------------------------------------------------------------
// Cron helpers
// ---------------------------------------------------------------------------

/// Expand named cron aliases (mirrors helios_daemon::scheduler::expand_alias).
fn expand_alias(expr: &str) -> String {
    match expr.trim() {
        "@hourly" => "0 * * * *".to_string(),
        "@daily" | "@midnight" => "0 0 * * *".to_string(),
        "@weekly" => "0 0 * * 0".to_string(),
        "@monthly" => "0 0 1 * *".to_string(),
        "@yearly" | "@annually" => "0 0 1 1 *".to_string(),
        other => other.to_string(),
    }
}

/// Validate a 5-field cron expression.
fn validate_cron(expr: &str) -> Result<(), RecurringSchedulerError> {
    // Prepend seconds field (same logic as daemon's parse_cron).
    let six_field = format!("0 {expr}");
    cron::Schedule::from_str(&six_field)
        .map(|_| ())
        .map_err(|e| RecurringSchedulerError::BadCron(e.to_string()))
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

/// Recurring schedule service backed by `~/.helios/schedules.toml`.
///
/// Thread-safe: all mutations are serialised through a `RwLock<Vec<_>>`.
/// Persists on every mutating call with atomic tmp-rename.
#[derive(Debug)]
pub struct RecurringSchedulerService {
    path: PathBuf,
    schedules: RwLock<Vec<RecurringScheduleEntry>>,
}

impl RecurringSchedulerService {
    /// Create a new service pointing at the given TOML path.
    ///
    /// Call [`RecurringSchedulerService::load`] before use.
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            schedules: RwLock::new(Vec::new()),
        }
    }

    /// Resolve the default path: `~/.helios/schedules.toml`.
    pub fn default_path() -> Result<PathBuf, RecurringSchedulerError> {
        std::env::var("HOME")
            .map(|h| PathBuf::from(h).join(".helios").join("schedules.toml"))
            .map_err(|_| RecurringSchedulerError::NoHome)
    }

    /// Load schedules from disk (no-op if file missing).
    pub async fn load(&self) -> Result<(), RecurringSchedulerError> {
        if !self.path.exists() {
            return Ok(());
        }
        let content = tokio::fs::read_to_string(&self.path)
            .await
            .map_err(|e| RecurringSchedulerError::Storage(e.to_string()))?;
        let file: ScheduleFile = toml::from_str(&content)
            .map_err(|e| RecurringSchedulerError::Storage(e.to_string()))?;
        *self.schedules.write().await = file.schedules;
        Ok(())
    }

    /// Persist schedules to disk atomically.
    async fn save(&self) -> Result<(), RecurringSchedulerError> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(|e| RecurringSchedulerError::Storage(e.to_string()))?;
        }
        let schedules = self.schedules.read().await.clone();
        let file = ScheduleFile { schedules };
        let content = toml::to_string_pretty(&file)
            .map_err(|e| RecurringSchedulerError::Storage(e.to_string()))?;
        let tmp = self.path.with_extension("toml.tmp");
        tokio::fs::write(&tmp, content.as_bytes())
            .await
            .map_err(|e| RecurringSchedulerError::Storage(e.to_string()))?;
        tokio::fs::rename(&tmp, &self.path)
            .await
            .map_err(|e| RecurringSchedulerError::Storage(e.to_string()))?;
        Ok(())
    }

    /// List all schedules.
    pub async fn list(&self) -> Vec<RecurringScheduleEntry> {
        self.schedules.read().await.clone()
    }

    /// Add a new recurring schedule.
    ///
    /// Validates the cron expression and expands aliases before storing.
    pub async fn add(
        &self,
        prompt: String,
        cron_expr: String,
        session_id: Option<String>,
        project_id: Option<String>,
    ) -> Result<RecurringScheduleEntry, RecurringSchedulerError> {
        let expanded = expand_alias(&cron_expr);
        validate_cron(&expanded)?;
        let entry = RecurringScheduleEntry {
            id: format!(
                "sched_{}",
                uuid::Uuid::new_v7(uuid::Timestamp::now(uuid::NoContext))
            ),
            prompt,
            cron: expanded,
            enabled: true,
            created_at: Utc::now().timestamp_millis(),
            last_fired: None,
            last_result: None,
            session_id,
            project_id,
        };
        self.schedules.write().await.push(entry.clone());
        self.save().await?;
        Ok(entry)
    }

    /// Cancel (remove) a schedule by ID.
    pub async fn cancel(&self, id: &str) -> Result<(), RecurringSchedulerError> {
        let mut schedules = self.schedules.write().await;
        let before = schedules.len();
        schedules.retain(|s| s.id != id);
        if schedules.len() == before {
            return Err(RecurringSchedulerError::NotFound(id.to_string()));
        }
        drop(schedules);
        self.save().await
    }

    /// Toggle enabled state of a schedule.
    pub async fn set_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> Result<(), RecurringSchedulerError> {
        let mut schedules = self.schedules.write().await;
        let entry = schedules
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| RecurringSchedulerError::NotFound(id.to_string()))?;
        entry.enabled = enabled;
        drop(schedules);
        self.save().await
    }

    /// Mark a schedule as "run now" by setting its last_fired to epoch
    /// (making it immediately due on the daemon's next check cycle).
    ///
    /// This is a best-effort trigger: the daemon will pick it up within
    /// its next sleep cycle (max 60s) and execute it headlessly.
    pub async fn run_now(&self, id: &str) -> Result<(), RecurringSchedulerError> {
        let mut schedules = self.schedules.write().await;
        let entry = schedules
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| RecurringSchedulerError::NotFound(id.to_string()))?;
        // Setting last_fired to epoch forces the daemon to treat the schedule
        // as immediately due on its next check. The daemon computes:
        //   next_fire(&sc.cron, reference_from_last_fired) <= now
        // With last_fired = epoch, any cron pattern fires within 1 minute.
        entry.last_fired = Some(0); // Unix epoch ms
        entry.last_result = Some("run now requested".to_string());
        drop(schedules);
        self.save().await
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn test_service(dir: &tempfile::TempDir) -> RecurringSchedulerService {
        let path = dir.path().join("schedules.toml");
        RecurringSchedulerService::new(path)
    }

    /// Empty service returns empty list.
    #[tokio::test]
    async fn test_list_empty() {
        let dir = tempdir().expect("tempdir");
        let svc = test_service(&dir);
        svc.load().await.expect("load");
        assert!(svc.list().await.is_empty());
    }

    /// Add with valid cron returns entry with expanded alias.
    #[tokio::test]
    async fn test_add_valid_cron() {
        let dir = tempdir().expect("tempdir");
        let svc = test_service(&dir);
        let entry = svc
            .add("run tests".to_string(), "@daily".to_string(), None, None)
            .await
            .expect("add");
        assert_eq!(entry.cron, "0 0 * * *");
        assert!(entry.enabled);
        assert_eq!(entry.prompt, "run tests");
    }

    /// Add with invalid cron returns BadCron error.
    #[tokio::test]
    async fn test_add_invalid_cron() {
        let dir = tempdir().expect("tempdir");
        let svc = test_service(&dir);
        let result = svc
            .add("bad".to_string(), "not a cron".to_string(), None, None)
            .await;
        assert!(
            matches!(result, Err(RecurringSchedulerError::BadCron(_))),
            "invalid cron should return BadCron"
        );
    }

    /// Cancel removes the schedule; cancel again returns NotFound.
    #[tokio::test]
    async fn test_cancel() {
        let dir = tempdir().expect("tempdir");
        let svc = test_service(&dir);
        let entry = svc
            .add("task".to_string(), "0 9 * * *".to_string(), None, None)
            .await
            .expect("add");
        svc.cancel(&entry.id).await.expect("cancel");
        assert!(svc.list().await.is_empty());
        let err = svc.cancel(&entry.id).await;
        assert!(matches!(err, Err(RecurringSchedulerError::NotFound(_))));
    }

    /// run_now sets last_fired to epoch.
    #[tokio::test]
    async fn test_run_now() {
        let dir = tempdir().expect("tempdir");
        let svc = test_service(&dir);
        let entry = svc
            .add("run now".to_string(), "@hourly".to_string(), None, None)
            .await
            .expect("add");
        svc.run_now(&entry.id).await.expect("run_now");
        let list = svc.list().await;
        assert_eq!(list[0].last_fired, Some(0));
    }

    /// set_enabled toggles enabled flag.
    #[tokio::test]
    async fn test_set_enabled() {
        let dir = tempdir().expect("tempdir");
        let svc = test_service(&dir);
        let entry = svc
            .add("toggle".to_string(), "0 9 * * *".to_string(), None, None)
            .await
            .expect("add");
        svc.set_enabled(&entry.id, false).await.expect("disable");
        let list = svc.list().await;
        assert!(!list[0].enabled);
    }
}
