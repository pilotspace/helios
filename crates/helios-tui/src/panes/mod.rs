//! Five-pane ratatui widgets. Each pane is a pure function of its state.

pub mod input;
pub mod plan_tree;
pub mod spinner;
pub mod status;
pub mod todo;
pub mod transcript;

pub use input::InputPane;
pub use plan_tree::{PlanTreePane, PlanTreeState, VerifyStatus};
pub use spinner::{Spinner, SpinnerKind};
pub use status::{StatusPane, StatusState};
pub use todo::{TodoPane, TodoState};
pub use transcript::{ToolCardStatus, TranscriptPane, TranscriptState};
