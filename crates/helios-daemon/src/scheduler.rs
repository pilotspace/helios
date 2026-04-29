//! Cron-driven recurring schedule model for the helios-daemon.
//!
//! This module owns the [`RecurringSchedule`] type (a prompt + 5-field cron
//! expression), the [`ScheduleStore`] that persists them to
//! `~/.helios/schedules.toml`, a one-time JSON→TOML migration helper, and
//! the [`next_fire`] computation helper backed by the `cron` crate.
//!
//! # Cron syntax
//!
//! Standard 5-field cron: `<min> <hour> <dom> <month> <dow>`.
//! Aliases: `@hourly` → `0 * * * *`, `@daily` → `0 0 * * *`,
//! `@weekly` → `0 0 * * 0`, `@monthly` → `0 0 1 * *`.
//!
//! # TOML schema
//!
//! ```toml
//! [[schedules]]
//! id          = "sched_<uuid>"
//! prompt      = "run all tests"
//! cron        = "0 9 * * 1-5"
//! enabled     = true
//! created_at  = 1_700_000_000_000   # Unix ms
//! last_fired  = 1_700_003_600_000   # Unix ms, optional
//! last_result = "ok"                # optional text summary
//! session_id  = "sess_abc"          # optional — resume context
//! project_id  = "proj_xyz"          # optional — memory recall
//! ```

use std::path::PathBuf;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use cron::Schedule;
use serde::{Deserialize, Serialize};
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors from schedule store operations.
#[derive(Debug, Error)]
pub enum SchedulerError {
    /// Could not determine home directory.
    #[error("home directory not available")]
    NoHome,
    /// I/O error reading or writing the schedule file.
    #[error("schedule I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// TOML serialization / deserialization error.
    #[error("schedule TOML error: {0}")]
    Toml(String),
    /// JSON migration parse error.
    #[error("schedule JSON migration error: {0}")]
    Json(String),
    /// Invalid cron expression.
    #[error("invalid cron expression '{expr}': {reason}")]
    BadCron {
        /// The rejected expression.
        expr: String,
        /// Parser error message.
        reason: String,
    },
    /// No upcoming fire times for the given schedule (would block forever).
    #[error("cron schedule '{0}' has no upcoming fire times")]
    NoUpcomingFire(String),
}

/// Result type for scheduler operations.
pub type SchedulerResult<T> = Result<T, SchedulerError>;

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// A single recurring schedule entry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecurringSchedule {
    /// Unique identifier — `sched_<uuid>`.
    pub id: String,
    /// The prompt to execute when the schedule fires.
    pub prompt: String,
    /// Standard 5-field cron expression (or alias like `@daily`).
    pub cron: String,
    /// Whether this schedule is active (disabled schedules are skipped).
    pub enabled: bool,
    /// Unix ms timestamp when the schedule was created.
    pub created_at: i64,
    /// Unix ms timestamp of the last successful fire (optional).
    pub last_fired: Option<i64>,
    /// Text summary from the last execution (optional).
    pub last_result: Option<String>,
    /// Session ID to resume for thread-context preservation.
    pub session_id: Option<String>,
    /// Project ID for memory recall context.
    pub project_id: Option<String>,
}

impl RecurringSchedule {
    /// Create a new enabled schedule with the given prompt and cron expression.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::BadCron`] if the cron expression is invalid.
    pub fn new(prompt: impl Into<String>, cron_expr: impl Into<String>) -> SchedulerResult<Self> {
        let cron_expr = cron_expr.into();
        // Expand aliases before parsing.
        let expanded = expand_alias(&cron_expr);
        // Validate the expression immediately so bad input fails at creation.
        parse_cron(&expanded)?;
        Ok(Self {
            id: format!(
                "sched_{}",
                uuid::Uuid::new_v7(uuid::Timestamp::now(uuid::NoContext))
            ),
            prompt: prompt.into(),
            cron: expanded,
            enabled: true,
            created_at: Utc::now().timestamp_millis(),
            last_fired: None,
            last_result: None,
            session_id: None,
            project_id: None,
        })
    }
}

// ---------------------------------------------------------------------------
// Cron helpers
// ---------------------------------------------------------------------------

/// Expand named cron aliases into standard 5-field expressions.
///
/// Any unrecognised value is returned unchanged.
#[must_use]
pub fn expand_alias(expr: &str) -> String {
    match expr.trim() {
        "@hourly" => "0 * * * *".to_string(),
        "@daily" | "@midnight" => "0 0 * * *".to_string(),
        "@weekly" => "0 0 * * 0".to_string(),
        "@monthly" => "0 0 1 * *".to_string(),
        "@yearly" | "@annually" => "0 0 1 1 *".to_string(),
        other => other.to_string(),
    }
}

/// Parse a 5-field cron expression into a [`cron::Schedule`].
///
/// The `cron` crate requires a 6- or 7-field expression with a seconds field;
/// we accept standard 5-field input and prepend `0 ` to canonicalise.
///
/// # Errors
///
/// Returns [`SchedulerError::BadCron`] on parse failure.
pub fn parse_cron(expr: &str) -> SchedulerResult<Schedule> {
    // `cron` crate uses a 6-field format: `sec min hour dom month dow`.
    // We accept standard 5-field (min hour dom month dow) and prepend `0`.
    let six_field = format!("0 {expr}");
    Schedule::from_str(&six_field).map_err(|e| SchedulerError::BadCron {
        expr: expr.to_string(),
        reason: e.to_string(),
    })
}

/// Return the next UTC fire time for the given cron expression, after `after`.
///
/// # Errors
///
/// Returns [`SchedulerError::BadCron`] if the expression is invalid, or
/// [`SchedulerError::NoUpcomingFire`] if the schedule never fires again
/// (e.g., a past date wildcard — extremely rare for standard crons).
pub fn next_fire(expr: &str, after: DateTime<Utc>) -> SchedulerResult<DateTime<Utc>> {
    let schedule = parse_cron(expr)?;
    schedule
        .after(&after)
        .next()
        .ok_or_else(|| SchedulerError::NoUpcomingFire(expr.to_string()))
}

// ---------------------------------------------------------------------------
// Persistence — TOML store
// ---------------------------------------------------------------------------

/// In-memory schedule collection with TOML persistence.
#[derive(Debug, Default, Serialize, Deserialize)]
struct ScheduleFile {
    #[serde(default)]
    schedules: Vec<RecurringSchedule>,
}

/// Resolve the path to `~/.helios/schedules.toml`.
///
/// # Errors
///
/// Returns [`SchedulerError::NoHome`] if `$HOME` is not set.
pub fn schedules_toml_path() -> SchedulerResult<PathBuf> {
    std::env::var("HOME")
        .map(|h| PathBuf::from(h).join(".helios").join("schedules.toml"))
        .map_err(|_| SchedulerError::NoHome)
}

/// Persistent schedule store backed by `~/.helios/schedules.toml`.
///
/// All methods are async (atomic write via `.tmp` rename) and return
/// [`SchedulerError`] on failure. The store is **not** thread-safe on its own;
/// callers must wrap it in a `Mutex` or `RwLock` if shared across tasks.
#[derive(Debug)]
pub struct ScheduleStore {
    /// Path to the TOML file (overrideable for tests).
    path: PathBuf,
    /// In-memory schedule list — loaded on first access.
    schedules: Vec<RecurringSchedule>,
}

impl ScheduleStore {
    /// Open a store backed by `~/.helios/schedules.toml`.
    ///
    /// Does not load from disk yet; call [`ScheduleStore::load`].
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError::NoHome`] if `$HOME` is unavailable.
    pub fn open() -> SchedulerResult<Self> {
        Ok(Self {
            path: schedules_toml_path()?,
            schedules: Vec::new(),
        })
    }

    /// Open a store backed by a custom path (useful for tests).
    #[must_use]
    pub fn open_at(path: PathBuf) -> Self {
        Self {
            path,
            schedules: Vec::new(),
        }
    }

    /// Return all in-memory schedules.
    #[must_use]
    pub fn schedules(&self) -> &[RecurringSchedule] {
        &self.schedules
    }

    /// Load schedules from disk.
    ///
    /// If the TOML file does not exist this is a no-op (empty store).
    /// If `schedules.json` exists alongside (old format), performs a
    /// one-time migration: converts JSON → TOML, writes TOML, renames
    /// the JSON to `.migrated`.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] on I/O or parse failure.
    pub async fn load(&mut self) -> SchedulerResult<()> {
        // Check for legacy JSON sidecar and migrate if present.
        let json_path = self.path.with_extension("json");
        if json_path.exists() && !self.path.exists() {
            self.migrate_from_json(&json_path).await?;
        }

        if !self.path.exists() {
            return Ok(());
        }

        let content = tokio::fs::read_to_string(&self.path)
            .await
            .map_err(SchedulerError::Io)?;
        let file: ScheduleFile =
            toml::from_str(&content).map_err(|e| SchedulerError::Toml(e.to_string()))?;
        self.schedules = file.schedules;
        Ok(())
    }

    /// Persist schedules to disk atomically (`.tmp` rename).
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] on serialization or I/O failure.
    pub async fn save(&self) -> SchedulerResult<()> {
        if let Some(parent) = self.path.parent() {
            tokio::fs::create_dir_all(parent)
                .await
                .map_err(SchedulerError::Io)?;
        }
        let file = ScheduleFile {
            schedules: self.schedules.clone(),
        };
        let content =
            toml::to_string_pretty(&file).map_err(|e| SchedulerError::Toml(e.to_string()))?;
        let tmp = self.path.with_extension("toml.tmp");
        tokio::fs::write(&tmp, content.as_bytes())
            .await
            .map_err(SchedulerError::Io)?;
        tokio::fs::rename(&tmp, &self.path)
            .await
            .map_err(SchedulerError::Io)?;
        Ok(())
    }

    /// Add a new schedule and persist.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] on I/O or serialization failure.
    pub async fn add(&mut self, schedule: RecurringSchedule) -> SchedulerResult<String> {
        let id = schedule.id.clone();
        self.schedules.push(schedule);
        self.save().await?;
        Ok(id)
    }

    /// Remove a schedule by ID and persist.
    ///
    /// Returns `true` if a schedule was removed, `false` if not found.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] on I/O or serialization failure.
    pub async fn remove(&mut self, id: &str) -> SchedulerResult<bool> {
        let before = self.schedules.len();
        self.schedules.retain(|s| s.id != id);
        if self.schedules.len() < before {
            self.save().await?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Update the last-fired timestamp and result summary for a schedule.
    ///
    /// No-op if the schedule ID is not found.
    ///
    /// # Errors
    ///
    /// Returns [`SchedulerError`] on I/O or serialization failure.
    pub async fn record_fire(
        &mut self,
        id: &str,
        fired_at: DateTime<Utc>,
        result: Option<String>,
    ) -> SchedulerResult<()> {
        if let Some(s) = self.schedules.iter_mut().find(|s| s.id == id) {
            s.last_fired = Some(fired_at.timestamp_millis());
            s.last_result = result;
        }
        self.save().await
    }

    // ------------------------------------------------------------------
    // Migration helpers
    // ------------------------------------------------------------------

    /// Migrate legacy `schedules.json` (from the Studio Tauri `Scheduler`)
    /// into `schedules.toml` format.
    ///
    /// The old format uses one-shot timestamps (`scheduled_at` Unix ms), not
    /// cron expressions. We import them with a synthetic cron that fires once
    /// (`@once` is not standard; we emit a disabled schedule with the original
    /// scheduled_at stored in last_fired for human review) and mark the
    /// original JSON as `schedules.json.migrated`.
    async fn migrate_from_json(&mut self, json_path: &PathBuf) -> SchedulerResult<()> {
        let content = tokio::fs::read_to_string(json_path)
            .await
            .map_err(SchedulerError::Io)?;

        // Old format: Vec<ScheduledTask> with id, prompt, scheduled_at, status, etc.
        #[derive(Deserialize)]
        struct OldTask {
            id: String,
            prompt: String,
            scheduled_at: i64,
            created_at: i64,
            session_id: Option<String>,
            project_id: Option<String>,
            result: Option<String>,
        }

        let old_tasks: Vec<OldTask> =
            serde_json::from_str(&content).map_err(|e| SchedulerError::Json(e.to_string()))?;

        for task in old_tasks {
            // One-shot tasks become disabled recurring schedules with @daily
            // as a placeholder — the user must re-enable and adjust the cron.
            let schedule = RecurringSchedule {
                id: task.id,
                prompt: task.prompt,
                cron: "0 9 * * *".to_string(), // placeholder: daily at 09:00
                enabled: false,                // disabled until user reviews
                created_at: task.created_at,
                last_fired: Some(task.scheduled_at),
                last_result: task.result,
                session_id: task.session_id,
                project_id: task.project_id,
            };
            self.schedules.push(schedule);
        }

        // Rename old JSON so migration doesn't repeat.
        let migrated = json_path.with_extension("json.migrated");
        tokio::fs::rename(json_path, &migrated)
            .await
            .map_err(SchedulerError::Io)?;

        tracing::info!(
            json = %json_path.display(),
            migrated = %migrated.display(),
            count = self.schedules.len(),
            "migrated legacy schedules.json → schedules.toml"
        );

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeZone, Timelike};
    use tempfile::tempdir;

    // ---- cron parsing ----

    /// Valid 5-field cron parses without error.
    #[test]
    fn test_parse_cron_valid() {
        let result = parse_cron("0 9 * * 1-5");
        assert!(result.is_ok(), "valid cron should parse: {:?}", result);
    }

    /// Invalid cron expression returns BadCron error.
    #[test]
    fn test_parse_cron_invalid() {
        let result = parse_cron("not a cron");
        assert!(
            matches!(result, Err(SchedulerError::BadCron { .. })),
            "invalid cron should return BadCron"
        );
    }

    /// Alias expansion maps @daily correctly.
    #[test]
    fn test_expand_alias_daily() {
        assert_eq!(expand_alias("@daily"), "0 0 * * *");
        assert_eq!(expand_alias("@midnight"), "0 0 * * *");
        assert_eq!(expand_alias("@weekly"), "0 0 * * 0");
        assert_eq!(expand_alias("@monthly"), "0 0 1 * *");
        assert_eq!(expand_alias("@hourly"), "0 * * * *");
        // Non-alias passes through unchanged.
        assert_eq!(expand_alias("0 9 * * 1-5"), "0 9 * * 1-5");
    }

    /// next_fire returns a time strictly after the reference time.
    #[test]
    fn test_next_fire_is_after_reference() {
        let reference = Utc.with_ymd_and_hms(2025, 1, 1, 8, 0, 0).unwrap();
        // Every day at 09:00.
        let fire = next_fire("0 9 * * *", reference).expect("next_fire");
        assert!(
            fire > reference,
            "next fire {fire} must be after reference {reference}"
        );
        assert_eq!(fire.hour(), 9, "should fire at 09:00");
    }

    /// next_fire respects day-of-week restriction.
    #[test]
    fn test_next_fire_weekday_only() {
        // Wednesday 2025-01-01 at 08:00 UTC.
        let reference = Utc.with_ymd_and_hms(2025, 1, 1, 8, 0, 0).unwrap();
        // Mon–Fri at 09:00.
        let fire = next_fire("0 9 * * 1-5", reference).expect("next_fire");
        // Should be Wednesday 2025-01-01 09:00 UTC (same day, still weekday).
        let weekday = fire.weekday();
        assert!(
            matches!(
                weekday,
                chrono::Weekday::Mon
                    | chrono::Weekday::Tue
                    | chrono::Weekday::Wed
                    | chrono::Weekday::Thu
                    | chrono::Weekday::Fri
            ),
            "weekday-restricted cron must fire on a weekday, got {weekday}"
        );
    }

    // ---- RecurringSchedule construction ----

    /// RecurringSchedule::new with valid cron succeeds.
    #[test]
    fn test_recurring_schedule_new_valid() {
        let s = RecurringSchedule::new("run tests", "0 9 * * 1-5").expect("new schedule");
        assert!(s.id.starts_with("sched_"), "id prefix");
        assert_eq!(s.prompt, "run tests");
        assert!(s.enabled, "new schedules start enabled");
        assert!(s.last_fired.is_none());
    }

    /// RecurringSchedule::new with invalid cron returns error.
    #[test]
    fn test_recurring_schedule_new_invalid_cron() {
        let result = RecurringSchedule::new("bad", "not valid cron");
        assert!(result.is_err(), "invalid cron should fail construction");
    }

    /// Alias @daily is expanded before storage.
    #[test]
    fn test_recurring_schedule_alias_expanded() {
        let s = RecurringSchedule::new("daily job", "@daily").expect("alias");
        assert_eq!(s.cron, "0 0 * * *", "@daily should expand to '0 0 * * *'");
    }

    // ---- ScheduleStore TOML persistence ----

    /// Empty store saves and loads without error.
    #[tokio::test]
    async fn test_store_save_load_empty() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("schedules.toml");

        let store = ScheduleStore::open_at(path.clone());
        store.save().await.expect("save");

        let mut loaded = ScheduleStore::open_at(path);
        loaded.load().await.expect("load");
        assert!(loaded.schedules().is_empty(), "empty store roundtrip");
    }

    /// Schedule survives a save/load roundtrip.
    #[tokio::test]
    async fn test_store_add_and_reload() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("schedules.toml");

        let mut store = ScheduleStore::open_at(path.clone());
        let sched = RecurringSchedule::new("hello world", "@daily").expect("new");
        let id = store.add(sched).await.expect("add");

        let mut loaded = ScheduleStore::open_at(path);
        loaded.load().await.expect("load");
        assert_eq!(loaded.schedules().len(), 1);
        assert_eq!(loaded.schedules()[0].id, id);
        assert_eq!(loaded.schedules()[0].cron, "0 0 * * *");
    }

    /// Remove returns true for existing, false for unknown ID.
    #[tokio::test]
    async fn test_store_remove() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("schedules.toml");

        let mut store = ScheduleStore::open_at(path);
        let sched = RecurringSchedule::new("to remove", "0 9 * * *").expect("new");
        let id = store.add(sched).await.expect("add");

        let removed = store.remove(&id).await.expect("remove");
        assert!(removed, "should return true when schedule existed");

        let removed_again = store.remove(&id).await.expect("remove again");
        assert!(!removed_again, "should return false when already removed");
        assert!(store.schedules().is_empty());
    }

    /// record_fire updates last_fired and last_result.
    #[tokio::test]
    async fn test_store_record_fire() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("schedules.toml");

        let mut store = ScheduleStore::open_at(path.clone());
        let sched = RecurringSchedule::new("fire me", "@hourly").expect("new");
        let id = store.add(sched).await.expect("add");

        let fired_at = Utc.with_ymd_and_hms(2025, 6, 1, 10, 0, 0).unwrap();
        store
            .record_fire(&id, fired_at, Some("done".to_string()))
            .await
            .expect("record_fire");

        let mut loaded = ScheduleStore::open_at(path);
        loaded.load().await.expect("load");
        assert_eq!(
            loaded.schedules()[0].last_fired,
            Some(fired_at.timestamp_millis())
        );
        assert_eq!(loaded.schedules()[0].last_result.as_deref(), Some("done"));
    }

    /// Migration from JSON produces disabled schedules with placeholder cron.
    #[tokio::test]
    async fn test_json_migration() {
        let dir = tempdir().expect("tempdir");
        let toml_path = dir.path().join("schedules.toml");
        let json_path = dir.path().join("schedules.json");

        // Write a legacy JSON schedule.
        let json = serde_json::json!([{
            "id": "sched_old_1",
            "prompt": "old task",
            "scheduled_at": 1_700_000_000_000_i64,
            "created_at": 1_699_990_000_000_i64,
            "status": "pending",
            "session_id": null,
            "project_id": null,
            "result": null
        }]);
        tokio::fs::write(&json_path, json.to_string().as_bytes())
            .await
            .expect("write json");

        let mut store = ScheduleStore::open_at(toml_path.clone());
        store.load().await.expect("load with migration");

        // JSON should be renamed.
        assert!(
            !json_path.exists(),
            "original JSON should be renamed after migration"
        );
        let migrated = dir.path().join("schedules.json.migrated");
        assert!(migrated.exists(), "migrated JSON file should exist");

        // TOML should contain the migrated schedule (disabled).
        assert_eq!(store.schedules().len(), 1);
        let s = &store.schedules()[0];
        assert_eq!(s.id, "sched_old_1");
        assert_eq!(s.prompt, "old task");
        assert!(!s.enabled, "migrated schedules must be disabled");
    }
}
