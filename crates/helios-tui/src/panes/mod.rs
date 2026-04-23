//! Five-pane ratatui widgets. Each pane is a pure function of its state.
//!
//! Plan 09-02 `Task 1` declares the spinner module; `Task 2` fills in the five
//! pane submodules (`transcript` / `plan_tree` / `todo` / `input` / `status`) and
//! extends the re-export list.

pub mod spinner;

pub use spinner::{Spinner, SpinnerKind};
