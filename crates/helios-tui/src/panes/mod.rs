//! Five-pane ratatui widgets. Each pane is a pure function of its state.
//!
//! W1 extensions: the Radiance Gutter, Sun Prompt, Sparkline, and Checkpoint
//! Scrubber widgets are additive — they compose alongside the legacy panes
//! and are exposed via their own re-exports.

pub mod gutter;
pub mod input;
pub mod plan_tree;
pub mod scrubber;
pub mod sparkline;
pub mod spinner;
pub mod status;
pub mod sun_prompt;
pub mod todo;
pub mod transcript;

pub use gutter::{GutterPane, GutterState};
pub use input::InputPane;
pub use plan_tree::{PlanTreePane, PlanTreeState, VerifyStatus};
pub use scrubber::{
    Checkpoint, CheckpointSource, InMemoryCheckpointSource, ScrubberPane, ScrubberState,
};
pub use sparkline::{SparklinePane, SparklineState};
pub use spinner::{Spinner, SpinnerKind};
pub use status::{StatusPane, StatusState};
pub use sun_prompt::{SunPrompt, SunPromptPane, SunPromptState};
pub use todo::{TodoPane, TodoState};
pub use transcript::{ToolCardStatus, TranscriptPane, TranscriptState};
