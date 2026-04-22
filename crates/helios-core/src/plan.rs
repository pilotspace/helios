//! Plan-tree node types. The Plan phase emits [`PlanStep`] nodes; the Verify
//! phase (see [`crate::verify`]) references steps by [`crate::id::PlanNodeId`].

use serde::{Deserialize, Serialize};

use crate::id::PlanNodeId;

/// One node of the plan tree. Children reference their parent via `parent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanStep {
    /// Unique identifier.
    pub id: PlanNodeId,
    /// Parent node; `None` for the root.
    pub parent: Option<PlanNodeId>,
    /// Short one-line summary (shown in TUI / logs).
    pub summary: String,
    /// Optional longer detail (prose, bullets, expected outcomes).
    pub detail: Option<String>,
    /// Current status — transitions monotonically forward in normal flow.
    pub status: PlanStepStatus,
}

/// Monotonic status for a [`PlanStep`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStepStatus {
    /// Not yet started.
    Pending,
    /// Currently executing.
    InProgress,
    /// Completed successfully (verify passed).
    Passed,
    /// Completed unsuccessfully (verify failed or step errored).
    Failed,
    /// Skipped (e.g., dependency failed, user cancelled).
    Skipped,
}

#[cfg(test)]
mod tests {
    use super::{PlanStep, PlanStepStatus};
    use crate::id::PlanNodeId;

    #[test]
    fn test_plan_step_serde_roundtrip() {
        let step = PlanStep {
            id: PlanNodeId::new(),
            parent: None,
            summary: "root".into(),
            detail: Some("first-plan-node".into()),
            status: PlanStepStatus::Pending,
        };
        let j = serde_json::to_string(&step).expect("serialize PlanStep");
        let back: PlanStep = serde_json::from_str(&j).expect("deserialize PlanStep");
        assert_eq!(step, back);
    }

    #[test]
    fn test_plan_step_status_serde_snake_case() {
        assert_eq!(
            serde_json::to_string(&PlanStepStatus::InProgress).unwrap(),
            "\"in_progress\""
        );
        assert_eq!(
            serde_json::to_string(&PlanStepStatus::Passed).unwrap(),
            "\"passed\""
        );
        assert_eq!(
            serde_json::to_string(&PlanStepStatus::Skipped).unwrap(),
            "\"skipped\""
        );
    }

    #[test]
    fn test_plan_step_with_parent() {
        let root_id = PlanNodeId::new();
        let child = PlanStep {
            id: PlanNodeId::new(),
            parent: Some(root_id),
            summary: "sub".into(),
            detail: None,
            status: PlanStepStatus::InProgress,
        };
        assert_eq!(child.parent, Some(root_id));
    }
}
