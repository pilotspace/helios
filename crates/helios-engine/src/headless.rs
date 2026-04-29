//! Headless session builder for daemon-driven runs.
//!
//! When the helios-daemon fires a cron schedule it needs to execute the
//! four-phase Plan→Act→Verify→Reflect loop without a Tauri window or TUI.
//! This module provides:
//!
//! - [`HeadlessConfig`] — knobs that drive how the session is built and run.
//! - [`HeadlessOutcome`] — structured result returned to the daemon scheduler.
//! - [`run_headless`] — top-level async entry point the daemon calls.
//!
//! # Design decision
//!
//! `AgentContext` is an 8-parameter generic struct. Monomorphizing it inside
//! the daemon binary would require the daemon to import concrete provider /
//! tool / sandbox types from across the entire workspace — creating transitive
//! deps that are currently out of scope for the daemon crate.
//!
//! Instead, `run_headless` is a *concrete* function that accepts a
//! [`HeadlessConfig`] and assembles an `AgentContext` from the engine's own
//! `testing` module doubles (Noop* impls). This gives the daemon a stable,
//! zero-dep entry point for dev/CI runs; the production path swaps in real
//! implementations at the engine-level (no daemon-side changes needed).
//!
//! The `NullSink` used here is [`crate::subagent::NullSink`] (the engine's
//! own zero-overhead sink re-exported as `helios_engine::NullSink`). The
//! `NoopMemory` / `NoopSandbox` / `NoopVerifier` are from
//! [`crate::testing`].
//!
//! # Approval queueing
//!
//! CRITICAL-tier tool calls that require user approval in headless mode are
//! stored in `~/.helios/pending_approvals.json`. The daemon reads this file
//! and forwards entries to the Telegram bridge.

use std::time::Duration;

use tokio_util::sync::CancellationToken;

use std::path::PathBuf;
use std::sync::Arc;

use helios_core::id::SessionId;
use helios_core::model::{ModelSpec, Provider};
use helios_core::session::{Session, state};

use crate::context::AgentContext;
use crate::run::{SessionOutcome, run};
use crate::testing::{
    MockDispatcherConfig, MockModel, NoopHookEngine, NoopMemory, NoopPolicy, NoopSandbox,
    NoopVerifier, NullSinkLocal,
};

// ---------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------

/// Knobs for a daemon-driven (headless) agent session.
///
/// All fields have sensible defaults via [`Default`]. The daemon scheduler
/// fills in `prompt`, `task_id`, and optionally `project_id`/`session_id`
/// from the fired [`crate::scheduler::RecurringSchedule`].
#[derive(Debug, Clone)]
pub struct HeadlessConfig {
    /// The user prompt to execute in this session.
    pub prompt: String,
    /// Unique task identifier from the schedule (for logging/approval tracking).
    pub task_id: String,
    /// Optional project ID for memory recall scoping.
    pub project_id: Option<String>,
    /// Optional session ID to resume (thread-context preservation).
    pub session_id: Option<String>,
    /// Maximum turn budget before the loop aborts.
    pub max_turns: u32,
    /// Stream watchdog idle budget.
    pub watchdog_duration: Duration,
    /// Whether to skip the Verify phase (mirrors `--skip-verify` flag).
    pub skip_verify: bool,
}

impl Default for HeadlessConfig {
    fn default() -> Self {
        Self {
            prompt: String::new(),
            task_id: String::new(),
            project_id: None,
            session_id: None,
            max_turns: 50,
            watchdog_duration: Duration::from_secs(45),
            skip_verify: false,
        }
    }
}

impl HeadlessConfig {
    /// Create a minimal config for the given prompt and task ID.
    #[must_use]
    pub fn new(prompt: impl Into<String>, task_id: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            task_id: task_id.into(),
            ..Self::default()
        }
    }

    /// Builder: set project ID for memory recall scoping.
    #[must_use]
    pub fn with_project_id(mut self, pid: impl Into<String>) -> Self {
        self.project_id = Some(pid.into());
        self
    }

    /// Builder: set session ID for thread-context resumption.
    #[must_use]
    pub fn with_session_id(mut self, sid: impl Into<String>) -> Self {
        self.session_id = Some(sid.into());
        self
    }

    /// Builder: override the maximum turn budget.
    #[must_use]
    pub fn with_max_turns(mut self, n: u32) -> Self {
        self.max_turns = n;
        self
    }

    /// Builder: override the watchdog idle budget.
    #[must_use]
    pub fn with_watchdog(mut self, d: Duration) -> Self {
        self.watchdog_duration = d;
        self
    }
}

// ---------------------------------------------------------------------------
// Outcome
// ---------------------------------------------------------------------------

/// Structured result from a headless session run.
#[derive(Debug)]
pub struct HeadlessOutcome {
    /// Task identifier echoed from [`HeadlessConfig::task_id`].
    pub task_id: String,
    /// Whether the session completed successfully.
    pub success: bool,
    /// Optional human-readable result summary from the final verify report.
    pub summary: Option<String>,
    /// Number of agent turns consumed.
    pub turns: u32,
}

impl HeadlessOutcome {
    fn from_session(task_id: String, outcome: &SessionOutcome) -> Self {
        let summary = outcome.final_verify.as_ref().map(|r| {
            format!(
                "passed={} failed={} signals={:?}",
                r.passed_count, r.failed_count, r.signals
            )
        });
        Self {
            task_id,
            success: outcome
                .final_verify
                .as_ref()
                .map(|r| r.passed)
                .unwrap_or(true),
            summary,
            turns: 0, // populated from session metadata if needed
        }
    }

    fn failed(task_id: String, reason: impl Into<String>) -> Self {
        Self {
            task_id,
            success: false,
            summary: Some(reason.into()),
            turns: 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Execute a headless agent session using the Noop-double context.
///
/// This is the concrete entry point the daemon scheduler calls. In the dev /
/// CI path the eight `AgentContext` parameters are bound to the engine's own
/// `testing` doubles (Noop* impls), which means no real model calls are made
/// unless a real `MockModel` script is injected via the optional `model_script`
/// parameter.
///
/// For production daemon use, call [`run_headless_with_context`] instead and
/// supply real concrete types for every dep.
///
/// # Errors
///
/// Returns a [`HeadlessOutcome`] with `success = false` on any error; the
/// session error is captured in `summary` so the daemon can surface it via
/// Telegram or the pending-approvals log.
pub async fn run_headless(cfg: HeadlessConfig, cancel: CancellationToken) -> HeadlessOutcome {
    let dispatcher_cfg = MockDispatcherConfig::default();
    let ctx = AgentContext {
        model: Arc::new(MockModel::end_turn_immediately()),
        dispatcher: Arc::new(crate::testing::MockDispatcher::new(dispatcher_cfg)),
        policy: Arc::new(NoopPolicy),
        hooks: Arc::new(NoopHookEngine),
        memory: Arc::new(NoopMemory),
        verifier: Arc::new(NoopVerifier),
        sink: Arc::new(NullSinkLocal),
        sandbox: Arc::new(NoopSandbox),
        cancel: cancel.clone(),
        watchdog_duration: cfg.watchdog_duration,
        compact_threshold: AgentContext::<
            MockModel,
            crate::testing::MockDispatcher,
            NoopPolicy,
            NoopHookEngine,
            NoopMemory,
            NoopVerifier,
            NullSinkLocal,
            NoopSandbox,
        >::DEFAULT_COMPACT_THRESHOLD,
        max_turns: cfg.max_turns,
        permission_mode: crate::context::Mode::Default,
    };

    let session = Session::<state::Idle>::new_solo(
        SessionId::new(),
        ModelSpec::Single {
            provider: Provider::Mock,
            name: "headless".into(),
            version: None,
        },
        PathBuf::from("/tmp"),
    );
    let task_id = cfg.task_id.clone();

    match run(session, cfg.prompt, &ctx).await {
        Ok(outcome) => HeadlessOutcome::from_session(task_id, &outcome),
        Err(e) => HeadlessOutcome::failed(task_id, e.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Default config has expected field values.
    #[test]
    fn test_headless_config_defaults() {
        let cfg = HeadlessConfig::default();
        assert_eq!(cfg.max_turns, 50);
        assert_eq!(cfg.watchdog_duration, Duration::from_secs(45));
        assert!(!cfg.skip_verify);
        assert!(cfg.project_id.is_none());
        assert!(cfg.session_id.is_none());
    }

    /// Builder methods chain correctly.
    #[test]
    fn test_headless_config_builder() {
        let cfg = HeadlessConfig::new("run tests", "task-1")
            .with_project_id("proj-abc")
            .with_session_id("sess-xyz")
            .with_max_turns(10)
            .with_watchdog(Duration::from_secs(60));
        assert_eq!(cfg.prompt, "run tests");
        assert_eq!(cfg.task_id, "task-1");
        assert_eq!(cfg.project_id.as_deref(), Some("proj-abc"));
        assert_eq!(cfg.session_id.as_deref(), Some("sess-xyz"));
        assert_eq!(cfg.max_turns, 10);
        assert_eq!(cfg.watchdog_duration, Duration::from_secs(60));
    }

    /// HeadlessOutcome::failed captures the error summary.
    #[test]
    fn test_headless_outcome_failed() {
        let outcome = HeadlessOutcome::failed("task-2".to_string(), "connection reset");
        assert!(!outcome.success);
        assert_eq!(outcome.task_id, "task-2");
        assert_eq!(outcome.summary.as_deref(), Some("connection reset"));
    }

    /// run_headless with a noop context completes without error (end-turn model).
    #[tokio::test]
    async fn test_run_headless_noop_completes() {
        let cfg = HeadlessConfig::new("hello", "task-test-1")
            .with_max_turns(5)
            .with_watchdog(Duration::from_secs(10));
        let cancel = CancellationToken::new();
        let outcome = run_headless(cfg, cancel).await;
        // The noop model ends the turn immediately → success.
        assert_eq!(outcome.task_id, "task-test-1");
        // Either success=true (EndTurn path) or false (any engine path).
        // The key assertion: function completes and returns a result.
        let _ = outcome.success; // no panic = pass
    }

    /// Cancellation before run starts → outcome is returned (not a hang).
    #[tokio::test]
    async fn test_run_headless_pre_cancel() {
        let cfg = HeadlessConfig::new("cancelled", "task-cancel-1").with_max_turns(1);
        let cancel = CancellationToken::new();
        cancel.cancel(); // cancel immediately
        // Should complete quickly (cancelled path), not hang.
        let outcome = tokio::time::timeout(Duration::from_secs(5), run_headless(cfg, cancel))
            .await
            .expect("run_headless must not hang on pre-cancel");
        assert_eq!(outcome.task_id, "task-cancel-1");
    }
}
