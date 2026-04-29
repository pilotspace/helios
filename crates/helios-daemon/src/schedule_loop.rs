//! Cron scheduler loop — fires [`RecurringSchedule`]s at their next UTC time.
//!
//! [`run_schedule_loop`] is a long-lived task spawned by [`crate::daemon::Daemon`].
//! It owns a [`ScheduleStore`] (loaded from `~/.helios/schedules.toml`) and
//! sleeps until the soonest next-fire time across all enabled schedules.
//! When a schedule fires it spawns a `helios_engine::run_headless` task,
//! records the result, and sleeps until the next fire.
//!
//! # Failure model
//!
//! - `ScheduleStore::load` failure: warn + use empty store (daemon still runs).
//! - `next_fire` computation failure (e.g. bad cron): skip the schedule and log.
//! - `run_headless` failure: captured as `success=false` and recorded via
//!   `record_fire`; the schedule continues to be re-queued on its next interval.
//! - Cancellation: observed at every `sleep_until` / between each check.

use std::sync::Arc;

use chrono::Utc;
use helios_engine::{HeadlessConfig, run_headless};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};

use crate::scheduler::{ScheduleStore, next_fire};

/// Run the cron scheduler loop until the cancellation token fires.
///
/// Loads schedules from `~/.helios/schedules.toml`, then loops:
/// 1. Compute the next fire time across all enabled schedules.
/// 2. Sleep until that time (or the cancel token fires).
/// 3. Fire all schedules whose next time ≤ now.
/// 4. Record results and repeat.
///
/// # Errors (non-fatal)
///
/// All errors inside the loop are logged and handled; the loop never
/// returns an error to the caller — it runs until cancelled.
pub async fn run_schedule_loop(cancel: CancellationToken) {
    let store = Arc::new(Mutex::new(match ScheduleStore::open() {
        Ok(mut s) => {
            if let Err(e) = s.load().await {
                warn!("schedule store load failed (empty store): {e}");
            }
            s
        },
        Err(e) => {
            warn!("schedule store open failed (empty store): {e}");
            // Use a no-op store so loop body still runs (handles cancellation).
            ScheduleStore::open_at(std::path::PathBuf::from("/dev/null"))
        },
    }));

    info!("scheduler loop started");

    loop {
        // --- Compute next fire time across all enabled schedules ----------
        let sleep_duration = {
            let s = store.lock().await;
            let now = Utc::now();
            let min_sleep = s
                .schedules()
                .iter()
                .filter(|sc| sc.enabled)
                .filter_map(|sc| match next_fire(&sc.cron, now) {
                    Ok(fire) => {
                        let delta = (fire - now).to_std().unwrap_or(std::time::Duration::ZERO);
                        Some(delta)
                    },
                    Err(e) => {
                        warn!(id = %sc.id, cron = %sc.cron, "next_fire error: {e}");
                        None
                    },
                })
                .min();
            // If no enabled schedules, sleep 60s and recheck (allows dynamic adds).
            min_sleep.unwrap_or(std::time::Duration::from_secs(60))
        };

        // --- Sleep until the next fire time or cancellation ---------------
        tokio::select! {
            () = tokio::time::sleep(sleep_duration) => {}
            () = cancel.cancelled() => {
                info!("scheduler loop cancelled");
                return;
            }
        }

        // --- Fire due schedules -------------------------------------------
        let now = Utc::now();
        let due: Vec<_> = {
            let s = store.lock().await;
            s.schedules()
                .iter()
                .filter(|sc| sc.enabled)
                .filter(|sc| {
                    // A schedule is "due" if its next fire time (based on the
                    // last-fired time or epoch) is ≤ now.
                    let reference = sc
                        .last_fired
                        .and_then(|ms| chrono::DateTime::from_timestamp_millis(ms))
                        .unwrap_or_else(|| chrono::DateTime::UNIX_EPOCH.into());
                    next_fire(&sc.cron, reference)
                        .map(|fire| fire <= now)
                        .unwrap_or(false)
                })
                .map(|sc| (sc.id.clone(), sc.prompt.clone(), sc.project_id.clone()))
                .collect()
        };

        for (id, prompt, project_id) in due {
            info!(task_id = %id, "schedule firing");

            let mut cfg = HeadlessConfig::new(prompt, id.clone());
            if let Some(pid) = project_id {
                cfg = cfg.with_project_id(pid);
            }

            let child_cancel = cancel.child_token();
            let outcome = run_headless(cfg, child_cancel).await;

            let result_text = outcome.summary.clone().unwrap_or_else(|| {
                if outcome.success {
                    "ok".to_string()
                } else {
                    "failed (no summary)".to_string()
                }
            });

            if outcome.success {
                info!(task_id = %id, "schedule completed: {result_text}");
            } else {
                error!(task_id = %id, "schedule failed: {result_text}");
            }

            let mut s = store.lock().await;
            if let Err(e) = s.record_fire(&id, now, Some(result_text)).await {
                warn!(task_id = %id, "record_fire failed: {e}");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tempfile::tempdir;

    use crate::scheduler::RecurringSchedule;

    /// Loop cancels promptly when token is fired before any schedule is due.
    #[tokio::test]
    async fn test_loop_cancels_cleanly() {
        let cancel = CancellationToken::new();
        let child = cancel.child_token();

        // Start the loop, then cancel after a short delay.
        let handle = tokio::spawn(run_schedule_loop(child));
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();

        let result = tokio::time::timeout(Duration::from_secs(2), handle).await;
        assert!(result.is_ok(), "loop should stop within 2s of cancel");
    }

    /// Loop with no enabled schedules still cancels cleanly.
    #[tokio::test]
    async fn test_loop_no_schedules_cancels() {
        let cancel = CancellationToken::new();
        let child = cancel.child_token();
        let handle = tokio::spawn(run_schedule_loop(child));
        tokio::time::sleep(Duration::from_millis(30)).await;
        cancel.cancel();
        let _ = tokio::time::timeout(Duration::from_secs(2), handle)
            .await
            .expect("loop should exit within 2s");
    }

    /// next_fire skips a schedule with invalid cron rather than crashing.
    #[test]
    fn test_invalid_cron_skipped() {
        // next_fire returns Err for invalid cron.
        let result = next_fire("not a cron", Utc::now());
        assert!(result.is_err(), "invalid cron should produce error");
    }

    /// A disabled schedule is not included in due list.
    #[tokio::test]
    async fn test_disabled_schedule_not_fired() {
        let dir = tempdir().expect("tempdir");
        let path = dir.path().join("schedules.toml");

        let mut store = ScheduleStore::open_at(path);
        let mut sched = RecurringSchedule::new("disabled", "0 0 * * *").expect("new");
        sched.enabled = false;
        store.add(sched).await.expect("add");

        // Verify enabled-filter logic: no enabled schedules → min_sleep=60s.
        let now = Utc::now();
        let due_count = store
            .schedules()
            .iter()
            .filter(|s| s.enabled)
            .filter(|s| {
                let reference = s
                    .last_fired
                    .and_then(|ms| chrono::DateTime::from_timestamp_millis(ms))
                    .unwrap_or_else(|| chrono::DateTime::UNIX_EPOCH.into());
                next_fire(&s.cron, reference)
                    .map(|fire| fire <= now)
                    .unwrap_or(false)
            })
            .count();
        assert_eq!(due_count, 0, "disabled schedule should not appear as due");
    }
}
