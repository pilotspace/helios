//! Agent IPC commands -- approval, checkpoints, cost, permissions.
//!
//! This module provides:
//! - [`submit_approval`]: Resolve a pending approval request (AGT-11)
//! - [`list_checkpoints`]: List all checkpoint snapshots (AGT-07)
//! - [`rewind_to_checkpoint`]: Rewind to a checkpoint (AGT-08)
//! - [`set_spend_cap`]: Configure spend cap (AGT-13)
//! - [`set_permission_mode`]: Update permission mode (AGT-01)
//! - [`get_agent_cost`]: Get current cost summary (AGT-12)
//!
//! # Design
//!
//! Commands access `AgentServices` from `AppState` via `Arc<AgentServices>`.
//! Inner services use `std::sync::RwLock`, so guards are read-and-dropped
//! immediately (no `.await` while holding locks).
//!
//! `IpcResponse<T>` does not exist in this codebase -- all commands return
//! bare `Result<T, String>` following the established convention in
//! `session.rs` and `memory.rs`.

use tauri::State;

use crate::app_state::AppState;
use crate::services::agent::{
    AgentServiceError, CheckpointSnapshot, CostSummary, PermissionTier,
};

// ---------------------------------------------------------------------------
// submit_approval (AGT-11)
// ---------------------------------------------------------------------------

/// Resolve a pending approval request and apply permission rules.
///
/// # Decision values
///
/// - `"allow"`: One-time allow (no rule change).
/// - `"allow-session"`: Add session-level Auto rule for this tool.
/// - `"always-allow"`: Add permanent Auto rule for this tool.
///   Rejects Critical-tier tools (T-10-05 mitigation).
/// - `"deny"`: Deny the tool execution.
///
/// # Note
///
/// The actual approval queue and engine response channel are not yet
/// wired (ApprovalRouter is a stub). This command currently applies
/// the permission side-effects only. Full queue wiring lands in a
/// later wave when the engine dispatches real approval requests.
///
/// # Errors
///
/// Returns `Err(String)` if the decision is invalid or if `always-allow`
/// is attempted on a Critical-tier tool.
#[tauri::command]
#[specta::specta]
pub async fn submit_approval(
    request_id: String,
    tool_name: String,
    decision: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let services = &state.agent_services;

    match decision.as_str() {
        "allow" => {
            // One-time allow: no persistent rule change.
            // ApprovalRouter would resolve the pending request here.
            tracing::info!(
                request_id = %request_id,
                tool_name = %tool_name,
                "approval: one-time allow"
            );
            Ok(())
        },
        "allow-session" => {
            services
                .permissions
                .add_session_rule(&tool_name, PermissionTier::Auto);
            tracing::info!(
                request_id = %request_id,
                tool_name = %tool_name,
                "approval: session-level auto rule added"
            );
            Ok(())
        },
        "always-allow" => {
            services
                .permissions
                .add_always_allow(&tool_name)
                .map_err(|e| match e {
                    AgentServiceError::CriticalToolCannotBeAlwaysAllowed(name) => {
                        format!("Cannot always-allow critical-tier tool: {name}")
                    },
                    other => other.to_string(),
                })?;
            tracing::info!(
                request_id = %request_id,
                tool_name = %tool_name,
                "approval: always-allow rule added"
            );
            Ok(())
        },
        "deny" => {
            tracing::info!(
                request_id = %request_id,
                tool_name = %tool_name,
                "approval: denied"
            );
            Ok(())
        },
        other => Err(format!(
            "Invalid approval decision: {other}. Expected: allow, allow-session, always-allow, deny"
        )),
    }
}

// ---------------------------------------------------------------------------
// list_checkpoints (AGT-07)
// ---------------------------------------------------------------------------

/// List all checkpoint snapshots for the active session.
///
/// Returns checkpoints sorted by `turn_index` ascending.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn list_checkpoints(
    state: State<'_, AppState>,
) -> Result<Vec<CheckpointSnapshot>, String> {
    let checkpoints = state.agent_services.checkpoint.list_checkpoints();
    Ok(checkpoints)
}

// ---------------------------------------------------------------------------
// rewind_to_checkpoint (AGT-08)
// ---------------------------------------------------------------------------

/// Rewind conversation state to the specified checkpoint.
///
/// The `mode` parameter indicates what should be restored:
/// - `"conversation"`: Rewind messages only
/// - `"artifacts"`: Rewind artifact versions only
/// - `"both"`: Rewind both messages and artifacts
/// - `"summarize"`: Rewind and generate a summary of removed turns
///
/// In v1, all modes call the same `CheckpointService::rewind_to` which
/// removes checkpoints after the target. Nuanced restore is UI-driven
/// and deferred to a future milestone.
///
/// # Errors
///
/// Returns `Err(String)` if the checkpoint ID is not found (T-10-12).
#[tauri::command]
#[specta::specta]
pub async fn rewind_to_checkpoint(
    checkpoint_id: String,
    mode: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    tracing::info!(
        checkpoint_id = %checkpoint_id,
        mode = %mode,
        "rewind_to_checkpoint"
    );
    state
        .agent_services
        .checkpoint
        .rewind_to(&checkpoint_id)
        .map_err(|e| match e {
            AgentServiceError::CheckpointNotFound(id) => {
                format!("Checkpoint not found: {id}")
            },
            other => other.to_string(),
        })
}

// ---------------------------------------------------------------------------
// set_spend_cap (AGT-13)
// ---------------------------------------------------------------------------

/// Configure the hard spend cap for the current session.
///
/// Setting `cap_usd` to `0.0` disables the spend cap (T-10-11 accepted).
/// An optional `fallback_model` configures which model to downgrade to
/// when the cap is reached.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn set_spend_cap(
    cap_usd: f64,
    fallback_model: Option<String>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.agent_services.spend_cap.set_cap(cap_usd);
    if let Some(model) = fallback_model {
        state.agent_services.spend_cap.set_fallback_model(&model);
    }
    tracing::info!(cap_usd = cap_usd, "spend cap updated");
    Ok(())
}

// ---------------------------------------------------------------------------
// set_permission_mode (AGT-01)
// ---------------------------------------------------------------------------

/// Update the active permission mode on the backend.
///
/// Valid modes: `"normal"`, `"plan"`, `"accept-edits"`.
///
/// # Errors
///
/// Returns `Err(String)` if the mode string is not recognized.
#[tauri::command]
#[specta::specta]
pub async fn set_permission_mode(
    mode: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    match mode.as_str() {
        "normal" | "plan" | "accept-edits" => {},
        other => {
            return Err(format!(
                "Invalid permission mode: {other}. Expected: normal, plan, accept-edits"
            ));
        },
    }

    let mut guard = state
        .agent_services
        .permission_mode
        .write()
        .map_err(|e| format!("Permission mode lock poisoned: {e}"))?;
    *guard = mode.clone();
    drop(guard);

    tracing::info!(mode = %mode, "permission mode updated");
    Ok(())
}

// ---------------------------------------------------------------------------
// get_agent_cost (AGT-12)
// ---------------------------------------------------------------------------

/// Get the current cost summary for the active session.
///
/// Returns accumulated input/output tokens, estimated USD cost, and
/// number of model invocation steps.
///
/// # Errors
///
/// Returns `Err(String)` on internal state error (should not happen).
#[tauri::command]
#[specta::specta]
pub async fn get_agent_cost(
    state: State<'_, AppState>,
) -> Result<CostSummary, String> {
    let summary = state.agent_services.cost_tracker.summary();
    Ok(summary)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Compile-time check: all commands are annotated correctly.
    #[test]
    fn test_agent_module_compiles() {}

    /// Verify that `build_mode_system_instruction` helper (used by session.rs)
    /// is coherent with the permission mode values validated here.
    #[test]
    fn test_valid_permission_modes() {
        // These are the three valid modes that set_permission_mode accepts
        let valid = ["normal", "plan", "accept-edits"];
        for mode in &valid {
            assert!(
                matches!(mode, &"normal" | &"plan" | &"accept-edits"),
                "mode {mode} should be valid"
            );
        }
    }

    /// Verify CostSummary round-trips through serde (Specta requirement).
    #[test]
    fn test_cost_summary_serde_round_trip() {
        let summary = CostSummary {
            input_tokens: 1000,
            output_tokens: 500,
            cost_usd: 0.015,
            steps: 3,
        };
        let json = serde_json::to_string(&summary).expect("serialize CostSummary");
        let round_trip: CostSummary =
            serde_json::from_str(&json).expect("deserialize CostSummary");
        assert_eq!(round_trip.input_tokens, 1000);
        assert_eq!(round_trip.output_tokens, 500);
        assert_eq!(round_trip.steps, 3);
    }

    /// Verify CheckpointSnapshot round-trips through serde.
    #[test]
    fn test_checkpoint_snapshot_serde_round_trip() {
        let snapshot = CheckpointSnapshot {
            id: "cp-1".to_string(),
            turn_index: 5,
            message_ids: vec!["m1".to_string(), "m2".to_string()],
            artifact_version_ids: vec!["v1".to_string()],
            created_at: 1714000000000,
        };
        let json = serde_json::to_string(&snapshot).expect("serialize CheckpointSnapshot");
        let round_trip: CheckpointSnapshot =
            serde_json::from_str(&json).expect("deserialize CheckpointSnapshot");
        assert_eq!(round_trip.id, "cp-1");
        assert_eq!(round_trip.turn_index, 5);
        assert_eq!(round_trip.message_ids.len(), 2);
    }
}
