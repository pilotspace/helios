//! Agent backend services for Helios Studio.
//!
//! Provides four services needed by the agent control surface:
//! - [`CheckpointService`]: Per-turn snapshots of conversation + artifact state.
//! - [`PermissionCascade`]: Tool classification into AUTO/DEFAULT/CRITICAL tiers.
//! - [`CostTracker`]: Token usage accumulation and cost estimation.
//! - [`SpendCapEnforcer`]: Downgrade-only spend cap enforcement (no hard stop).

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors returned by agent service operations.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type, thiserror::Error)]
pub enum AgentServiceError {
    /// Requested checkpoint was not found.
    #[error("checkpoint not found: {0}")]
    CheckpointNotFound(String),
    /// Attempted to always-allow a critical-tier tool (T-10-05 mitigation).
    #[error("cannot always-allow critical-tier tool: {0}")]
    CriticalToolCannotBeAlwaysAllowed(String),
}

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

/// A per-turn snapshot of conversation and artifact state.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CheckpointSnapshot {
    /// Unique checkpoint identifier.
    pub id: String,
    /// Turn index when this checkpoint was created.
    pub turn_index: u32,
    /// Message IDs captured at this checkpoint.
    pub message_ids: Vec<String>,
    /// Artifact version IDs captured at this checkpoint.
    pub artifact_version_ids: Vec<String>,
    /// Timestamp (ms since epoch) when checkpoint was created.
    pub created_at: i64,
}

/// Permission tier for tool classification.
///
/// - `Auto`: Tool executes without any UI prompt (read-only tools).
/// - `Default`: Inline approval card shown to user.
/// - `Critical`: Blocking modal with 5-min auto-reject timer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum PermissionTier {
    /// No UI, executes automatically (read-only tools).
    Auto,
    /// Inline approval card shown.
    Default,
    /// Blocking modal with auto-reject countdown.
    Critical,
}

/// Spend cap enforcement result.
///
/// DESIGN DECISION: Downgrade-only, no hard stop. When the spend cap is
/// reached, the active model switches to the configured fallback model on
/// the NEXT turn (not mid-stream). The user can override the cap at any
/// time. There is no `Stop` variant -- the agent always continues with
/// the cheaper model.
///
/// Rationale: mid-session model swap is engine-level (TwoTierModel
/// composition) and out of scope for Studio v1. The user-facing behavior
/// is: warning toast at 80%, model downgrade toast + fallback at 100%.
#[derive(Clone, Debug, PartialEq)]
pub enum SpendCapAction {
    /// Cost is below 80% of cap. No action needed.
    Continue,
    /// Cost is 80-99% of cap. Show warning toast.
    Warn {
        /// Percentage of cap consumed (80.0 .. 100.0).
        percentage: f64,
    },
    /// Cost >= 100% of cap. Switch to fallback model on next turn.
    /// The `fallback_model` field contains the model ID to switch to.
    /// If no fallback is configured, defaults to cheapest available model.
    Downgrade {
        /// Model ID to switch to.
        fallback_model: String,
    },
}

/// Tool category for permission classification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub enum ToolCategory {
    /// Read-only operations.
    ReadOnly,
    /// Write operations.
    Write,
    /// Execution / command operations.
    Execute,
    /// Destructive operations (rm, delete, drop, etc.).
    Destructive,
}

/// Snapshot of accumulated cost for the current session.
///
/// Returned by [`CostTracker::summary`] and surfaced via the `get_agent_cost` IPC command.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CostSummary {
    /// Total input tokens consumed.
    pub input_tokens: u64,
    /// Total output tokens consumed.
    pub output_tokens: u64,
    /// Estimated cost in USD.
    pub cost_usd: f64,
    /// Number of model invocations.
    pub steps: u32,
}

// ---------------------------------------------------------------------------
// CheckpointService
// ---------------------------------------------------------------------------

/// Per-turn checkpoint storage for conversation and artifact snapshots.
///
/// Checkpoints are stored in-memory (not Lunaris Episodes) for Studio v1.
/// A future milestone replaces this with real Lunaris Episode storage.
pub struct CheckpointService {
    checkpoints: RwLock<Vec<CheckpointSnapshot>>,
}

impl CheckpointService {
    /// Create a new empty checkpoint service.
    pub fn new() -> Self {
        unimplemented!("RED phase -- CheckpointService::new")
    }

    /// Create a checkpoint at the given turn index.
    ///
    /// Returns the generated checkpoint ID.
    pub fn create_checkpoint(
        &self,
        _turn_index: u32,
        _msg_ids: Vec<String>,
        _artifact_ids: Vec<String>,
    ) -> String {
        unimplemented!("RED phase -- create_checkpoint")
    }

    /// Retrieve a checkpoint by ID.
    pub fn get_checkpoint(&self, _id: &str) -> Option<CheckpointSnapshot> {
        unimplemented!("RED phase -- get_checkpoint")
    }

    /// List all checkpoints sorted by turn_index ascending.
    pub fn list_checkpoints(&self) -> Vec<CheckpointSnapshot> {
        unimplemented!("RED phase -- list_checkpoints")
    }

    /// Remove all checkpoints with turn_index greater than the target checkpoint's turn_index.
    pub fn rewind_to(&self, _checkpoint_id: &str) -> Result<(), AgentServiceError> {
        unimplemented!("RED phase -- rewind_to")
    }

    /// Remove all checkpoints.
    pub fn clear(&self) {
        unimplemented!("RED phase -- clear")
    }
}

impl std::fmt::Debug for CheckpointService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CheckpointService").finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// PermissionCascade
// ---------------------------------------------------------------------------

/// Tool permission classification with session-level overrides.
///
/// Hardcoded rules classify tools into three tiers based on tool name
/// keywords. Session-level overrides allow the user to promote tools
/// to `Auto` for the current session.
pub struct PermissionCascade {
    default_rules: HashMap<String, PermissionTier>,
    session_overrides: RwLock<HashMap<String, PermissionTier>>,
    always_allow: RwLock<HashSet<String>>,
}

impl PermissionCascade {
    /// Create a new permission cascade with hardcoded default rules.
    pub fn new() -> Self {
        unimplemented!("RED phase -- PermissionCascade::new")
    }

    /// Classify a tool name into a permission tier.
    ///
    /// Priority: always_allow > session_overrides > default_rules > Default (fallback).
    pub fn classify(&self, _tool_name: &str) -> PermissionTier {
        unimplemented!("RED phase -- classify")
    }

    /// Add a session-level permission override for a tool.
    pub fn add_session_rule(&self, _tool_name: &str, _tier: PermissionTier) {
        unimplemented!("RED phase -- add_session_rule")
    }

    /// Mark a tool as permanently Auto for this session.
    ///
    /// # Errors
    ///
    /// Returns [`AgentServiceError::CriticalToolCannotBeAlwaysAllowed`] if
    /// the tool is classified as Critical (T-10-05 mitigation).
    pub fn add_always_allow(&self, _tool_name: &str) -> Result<(), AgentServiceError> {
        unimplemented!("RED phase -- add_always_allow")
    }
}

impl std::fmt::Debug for PermissionCascade {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PermissionCascade").finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// CostTracker
// ---------------------------------------------------------------------------

/// Token usage accumulator with cost estimation.
///
/// Tracks input/output tokens across model invocations and estimates
/// cost in USD from a hardcoded model pricing table. Uses atomic operations
/// for thread-safe accumulation without locks.
pub struct CostTracker {
    input_tokens: AtomicU64,
    output_tokens: AtomicU64,
    steps: AtomicU32,
    /// (input_cost_per_1m, output_cost_per_1m) keyed by model name.
    model_costs: HashMap<String, (f64, f64)>,
    /// Accumulated cost in USD (requires lock due to f64 non-atomic).
    accumulated_cost_usd: RwLock<f64>,
}

impl CostTracker {
    /// Create a new cost tracker with the default model pricing table.
    pub fn new() -> Self {
        unimplemented!("RED phase -- CostTracker::new")
    }

    /// Record token usage for a single model invocation.
    pub fn record_usage(&self, _input: u32, _output: u32, _model: &str) {
        unimplemented!("RED phase -- record_usage")
    }

    /// Get accumulated totals: (input_tokens, output_tokens, steps).
    pub fn get_totals(&self) -> (u64, u64, u32) {
        unimplemented!("RED phase -- get_totals")
    }

    /// Get estimated cost in USD based on accumulated usage.
    pub fn estimated_cost_usd(&self) -> f64 {
        unimplemented!("RED phase -- estimated_cost_usd")
    }

    /// Get context window usage as a percentage (0.0 .. 100.0).
    pub fn context_window_percent(&self, _model: &str) -> f64 {
        unimplemented!("RED phase -- context_window_percent")
    }

    /// Reset all accumulators to zero.
    pub fn reset(&self) {
        unimplemented!("RED phase -- reset")
    }

    /// Get a snapshot of accumulated cost for the current session.
    pub fn summary(&self) -> CostSummary {
        unimplemented!("RED phase -- summary")
    }
}

impl std::fmt::Debug for CostTracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CostTracker").finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// SpendCapEnforcer
// ---------------------------------------------------------------------------

/// Downgrade-only spend cap enforcement.
///
/// When the accumulated cost reaches the configured cap, the enforcer
/// returns [`SpendCapAction::Downgrade`] with the configured fallback model.
/// There is **no hard stop** -- the agent always continues with the cheaper model.
pub struct SpendCapEnforcer {
    cap_usd: RwLock<f64>,
    fallback_model: RwLock<Option<String>>,
}

impl SpendCapEnforcer {
    /// Create a new enforcer with the given cap (0.0 = disabled).
    pub fn new(_cap_usd: f64) -> Self {
        unimplemented!("RED phase -- SpendCapEnforcer::new")
    }

    /// Check the current cost against the cap.
    ///
    /// Returns the appropriate action based on the percentage consumed.
    pub fn check(&self, _current_cost_usd: f64) -> SpendCapAction {
        unimplemented!("RED phase -- check")
    }

    /// Update the configured cap.
    pub fn set_cap(&self, _cap: f64) {
        unimplemented!("RED phase -- set_cap")
    }

    /// Configure the fallback model for downgrade.
    pub fn set_fallback_model(&self, _model: &str) {
        unimplemented!("RED phase -- set_fallback_model")
    }
}

impl std::fmt::Debug for SpendCapEnforcer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpendCapEnforcer").finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // ===================================================================
    // CheckpointService tests
    // ===================================================================

    // Test 1: create_checkpoint stores a snapshot and returns checkpoint_id
    #[test]
    fn test_create_checkpoint_stores_and_returns_id() {
        let svc = CheckpointService::new();
        let id = svc.create_checkpoint(
            0,
            vec!["msg-1".to_string()],
            vec!["art-v1".to_string()],
        );
        assert!(!id.is_empty(), "checkpoint id should not be empty");

        let cp = svc.get_checkpoint(&id);
        assert!(cp.is_some(), "should find the created checkpoint");
        let cp = cp.expect("checkpoint should exist");
        assert_eq!(cp.turn_index, 0);
        assert_eq!(cp.message_ids, vec!["msg-1".to_string()]);
        assert_eq!(cp.artifact_version_ids, vec!["art-v1".to_string()]);
    }

    // Test 2: get_checkpoint(id) retrieves the stored snapshot
    #[test]
    fn test_get_checkpoint_retrieves_stored() {
        let svc = CheckpointService::new();
        let id = svc.create_checkpoint(
            1,
            vec!["msg-2".to_string()],
            vec!["art-v2".to_string()],
        );
        let cp = svc.get_checkpoint(&id).expect("checkpoint should exist");
        assert_eq!(cp.turn_index, 1);
        assert_eq!(cp.message_ids, vec!["msg-2".to_string()]);
    }

    // Test 3: get_checkpoint(nonexistent_id) returns None
    #[test]
    fn test_get_checkpoint_nonexistent_returns_none() {
        let svc = CheckpointService::new();
        let cp = svc.get_checkpoint("no-such-id");
        assert!(cp.is_none(), "nonexistent checkpoint should return None");
    }

    // Test 4: list_checkpoints returns all checkpoints sorted by turn_index ascending
    #[test]
    fn test_list_checkpoints_sorted_ascending() {
        let svc = CheckpointService::new();
        svc.create_checkpoint(3, vec![], vec![]);
        svc.create_checkpoint(1, vec![], vec![]);
        svc.create_checkpoint(2, vec![], vec![]);

        let list = svc.list_checkpoints();
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].turn_index, 1);
        assert_eq!(list[1].turn_index, 2);
        assert_eq!(list[2].turn_index, 3);
    }

    // Test 5: rewind_to(checkpoint_id) removes all checkpoints with turn_index > target
    #[test]
    fn test_rewind_to_removes_later_checkpoints() {
        let svc = CheckpointService::new();
        let id1 = svc.create_checkpoint(1, vec![], vec![]);
        let _id2 = svc.create_checkpoint(2, vec![], vec![]);
        let _id3 = svc.create_checkpoint(3, vec![], vec![]);

        svc.rewind_to(&id1).expect("rewind should succeed");

        let list = svc.list_checkpoints();
        assert_eq!(list.len(), 1, "only checkpoint at turn_index 1 should remain");
        assert_eq!(list[0].turn_index, 1);
    }

    // Test 6: clear() removes all checkpoints
    #[test]
    fn test_clear_removes_all() {
        let svc = CheckpointService::new();
        svc.create_checkpoint(1, vec![], vec![]);
        svc.create_checkpoint(2, vec![], vec![]);

        svc.clear();

        let list = svc.list_checkpoints();
        assert!(list.is_empty(), "all checkpoints should be removed after clear");
    }

    // ===================================================================
    // PermissionCascade tests
    // ===================================================================

    // Test 7: classify("Read") returns PermissionTier::Auto
    #[test]
    fn test_classify_read_returns_auto() {
        let cascade = PermissionCascade::new();
        assert_eq!(cascade.classify("Read"), PermissionTier::Auto);
    }

    // Test 8: classify("Write") returns PermissionTier::Default
    #[test]
    fn test_classify_write_returns_default() {
        let cascade = PermissionCascade::new();
        assert_eq!(cascade.classify("Write"), PermissionTier::Default);
    }

    // Test 9: classify("Bash") returns PermissionTier::Default
    #[test]
    fn test_classify_bash_returns_default() {
        let cascade = PermissionCascade::new();
        assert_eq!(cascade.classify("Bash"), PermissionTier::Default);
    }

    // Test 10: classify("ArtifactCreate") returns PermissionTier::Default
    #[test]
    fn test_classify_artifact_create_returns_default() {
        let cascade = PermissionCascade::new();
        assert_eq!(cascade.classify("ArtifactCreate"), PermissionTier::Default);
    }

    // Test 11: classify for destructive tool names returns PermissionTier::Critical
    #[test]
    fn test_classify_destructive_returns_critical() {
        let cascade = PermissionCascade::new();
        assert_eq!(cascade.classify("dangerous_command"), PermissionTier::Critical);
        assert_eq!(cascade.classify("rm"), PermissionTier::Critical);
        assert_eq!(cascade.classify("delete"), PermissionTier::Critical);
        assert_eq!(cascade.classify("drop"), PermissionTier::Critical);
    }

    // Test 12: classify returns Default for unknown tools (safe default)
    #[test]
    fn test_classify_unknown_returns_default() {
        let cascade = PermissionCascade::new();
        assert_eq!(cascade.classify("some_unknown_tool"), PermissionTier::Default);
    }

    // Test 13: add_session_rule overrides classification for session
    #[test]
    fn test_add_session_rule_overrides_classification() {
        let cascade = PermissionCascade::new();
        // Write is normally Default
        assert_eq!(cascade.classify("Write"), PermissionTier::Default);

        cascade.add_session_rule("Write", PermissionTier::Auto);
        assert_eq!(cascade.classify("Write"), PermissionTier::Auto);
    }

    // Test 14: add_always_allow marks tool as permanently Auto for session
    #[test]
    fn test_add_always_allow_marks_auto() {
        let cascade = PermissionCascade::new();
        // Bash is normally Default
        assert_eq!(cascade.classify("Bash"), PermissionTier::Default);

        cascade.add_always_allow("Bash").expect("should succeed for non-critical tool");
        assert_eq!(cascade.classify("Bash"), PermissionTier::Auto);
    }

    // Test 14b (T-10-05): add_always_allow rejects critical-tier tools
    #[test]
    fn test_add_always_allow_rejects_critical() {
        let cascade = PermissionCascade::new();
        let result = cascade.add_always_allow("rm");
        assert!(result.is_err(), "should reject critical-tier tool");
        match result.unwrap_err() {
            AgentServiceError::CriticalToolCannotBeAlwaysAllowed(name) => {
                assert_eq!(name, "rm");
            },
            other => panic!("expected CriticalToolCannotBeAlwaysAllowed, got: {other:?}"),
        }
    }

    // ===================================================================
    // CostTracker tests
    // ===================================================================

    // Test 15: record_usage accumulates tokens
    #[test]
    fn test_record_usage_accumulates() {
        let tracker = CostTracker::new();
        tracker.record_usage(100, 50, "claude-4-sonnet");

        let (input, output, steps) = tracker.get_totals();
        assert_eq!(input, 100);
        assert_eq!(output, 50);
        assert_eq!(steps, 1);
    }

    // Test 16: After 3 record_usage calls, get_totals returns sums
    #[test]
    fn test_get_totals_returns_sum() {
        let tracker = CostTracker::new();
        tracker.record_usage(100, 50, "claude-4-sonnet");
        tracker.record_usage(200, 100, "claude-4-sonnet");
        tracker.record_usage(300, 150, "claude-4-sonnet");

        let (input, output, steps) = tracker.get_totals();
        assert_eq!(input, 600);
        assert_eq!(output, 300);
        assert_eq!(steps, 3);
    }

    // Test 17: estimated_cost_usd computes from model pricing table
    #[test]
    fn test_estimated_cost_usd() {
        let tracker = CostTracker::new();
        // claude-4-sonnet: $3/$15 per 1M tokens
        // 1_000_000 input tokens = $3.00, 500_000 output tokens = $7.50
        tracker.record_usage(1_000_000, 500_000, "claude-4-sonnet");

        let cost = tracker.estimated_cost_usd();
        let expected = 3.0 + 7.5; // $10.50
        assert!(
            (cost - expected).abs() < 1e-9,
            "expected {expected}, got {cost}"
        );
    }

    // Test 18: steps increments by 1 per record_usage call
    #[test]
    fn test_steps_increment() {
        let tracker = CostTracker::new();
        tracker.record_usage(10, 5, "claude-4-sonnet");
        tracker.record_usage(10, 5, "claude-4-sonnet");
        tracker.record_usage(10, 5, "claude-4-sonnet");

        let (_, _, steps) = tracker.get_totals();
        assert_eq!(steps, 3);
    }

    // Test 19: reset zeros all accumulators
    #[test]
    fn test_reset_zeros_accumulators() {
        let tracker = CostTracker::new();
        tracker.record_usage(1000, 500, "claude-4-sonnet");

        tracker.reset();

        let (input, output, steps) = tracker.get_totals();
        assert_eq!(input, 0);
        assert_eq!(output, 0);
        assert_eq!(steps, 0);
        let cost = tracker.estimated_cost_usd();
        assert!((cost).abs() < 1e-9, "cost should be 0 after reset, got {cost}");
    }

    // Test 20: context_window_percent returns usage / model limit * 100
    #[test]
    fn test_context_window_percent() {
        let tracker = CostTracker::new();
        // claude-4-sonnet has 200k context window
        tracker.record_usage(100_000, 0, "claude-4-sonnet");

        let percent = tracker.context_window_percent("claude-4-sonnet");
        // 100_000 / 200_000 * 100 = 50.0
        assert!(
            (percent - 50.0).abs() < 1e-9,
            "expected 50.0%, got {percent}%"
        );
    }

    // Test 28: summary() returns CostSummary with current totals and estimated cost
    #[test]
    fn test_summary_returns_cost_summary() {
        let tracker = CostTracker::new();
        tracker.record_usage(1000, 500, "claude-4-sonnet");
        tracker.record_usage(2000, 1000, "claude-4-sonnet");

        let summary = tracker.summary();
        assert_eq!(summary.input_tokens, 3000);
        assert_eq!(summary.output_tokens, 1500);
        assert_eq!(summary.steps, 2);
        // claude-4-sonnet: $3/$15 per 1M tokens
        // 3000 input: 3000/1_000_000 * 3.0 = 0.009
        // 1500 output: 1500/1_000_000 * 15.0 = 0.0225
        let expected_cost = 0.009 + 0.0225;
        assert!(
            (summary.cost_usd - expected_cost).abs() < 1e-9,
            "expected {expected_cost}, got {}",
            summary.cost_usd
        );
    }

    // ===================================================================
    // SpendCapEnforcer tests
    // ===================================================================

    // Test 21: check(cost=0.50, cap=5.00) returns Continue
    #[test]
    fn test_check_below_threshold_returns_continue() {
        let enforcer = SpendCapEnforcer::new(5.00);
        let action = enforcer.check(0.50);
        assert_eq!(action, SpendCapAction::Continue);
    }

    // Test 22: check(cost=4.00, cap=5.00) returns Warn { percentage: 80.0 }
    #[test]
    fn test_check_at_80_percent_returns_warn() {
        let enforcer = SpendCapEnforcer::new(5.00);
        let action = enforcer.check(4.00);
        match action {
            SpendCapAction::Warn { percentage } => {
                assert!(
                    (percentage - 80.0).abs() < 1e-9,
                    "expected 80.0%, got {percentage}%"
                );
            },
            other => panic!("expected Warn, got {other:?}"),
        }
    }

    // Test 23: check(cost=5.00, cap=5.00) returns Downgrade
    #[test]
    fn test_check_at_100_percent_returns_downgrade() {
        let enforcer = SpendCapEnforcer::new(5.00);
        let action = enforcer.check(5.00);
        match action {
            SpendCapAction::Downgrade { fallback_model } => {
                assert!(
                    !fallback_model.is_empty(),
                    "fallback model should not be empty"
                );
            },
            other => panic!("expected Downgrade, got {other:?}"),
        }
    }

    // Test 24: check with cap=0.0 (disabled) always returns Continue
    #[test]
    fn test_check_disabled_cap_returns_continue() {
        let enforcer = SpendCapEnforcer::new(0.0);
        let action = enforcer.check(999.99);
        assert_eq!(action, SpendCapAction::Continue);
    }

    // Test 25: set_cap updates the configured cap
    #[test]
    fn test_set_cap_updates_cap() {
        let enforcer = SpendCapEnforcer::new(5.00);
        // Initially 0.50/5.00 = 10% -> Continue
        assert_eq!(enforcer.check(0.50), SpendCapAction::Continue);

        // Lower cap to 0.50 -> 0.50/0.50 = 100% -> Downgrade
        enforcer.set_cap(0.50);
        match enforcer.check(0.50) {
            SpendCapAction::Downgrade { .. } => {},
            other => panic!("expected Downgrade after set_cap, got {other:?}"),
        }
    }

    // Test 26: set_fallback_model configures the downgrade target
    #[test]
    fn test_set_fallback_model_configures_target() {
        let enforcer = SpendCapEnforcer::new(1.00);
        enforcer.set_fallback_model("claude-haiku");

        let action = enforcer.check(1.00);
        match action {
            SpendCapAction::Downgrade { fallback_model } => {
                assert_eq!(fallback_model, "claude-haiku");
            },
            other => panic!("expected Downgrade with claude-haiku, got {other:?}"),
        }
    }

    // Test 27: check(cost=10.00, cap=5.00) still returns Downgrade (not Stop)
    #[test]
    fn test_check_over_cap_returns_downgrade_not_stop() {
        let enforcer = SpendCapEnforcer::new(5.00);
        let action = enforcer.check(10.00);
        match action {
            SpendCapAction::Downgrade { .. } => {
                // Correct: no Stop variant exists, always Downgrade
            },
            other => panic!("expected Downgrade (no Stop variant), got {other:?}"),
        }
    }
}
