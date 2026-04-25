//! Line-level diff engine using the `similar` crate.
//!
//! Produces structured [`DiffHunk`] output suitable for per-hunk
//! accept/reject UI in the TUI (Phase 8).
//!
//! # Content semantics
//!
//! - [`DiffOp::Insert`]: `content` contains the **new** lines.
//! - [`DiffOp::Delete`]: `content` contains the **old** lines.
//! - [`DiffOp::Equal`]: `content` contains the common lines.

use crate::types::{DiffHunk, DiffOp};

/// Compute a line-level diff between `old` and `new`, returning structured
/// hunks grouped with up to 3 lines of context.
///
/// For identical inputs, returns an empty `Vec`.
#[must_use]
pub fn diff_lines(_old: &str, _new: &str) -> Vec<DiffHunk> {
    todo!("diff_lines not yet implemented")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diff_lines_change() {
        let hunks = diff_lines("hello\nworld\n", "hello\nrust\n");
        // Should have at least one hunk with a Delete for "world" and Insert for "rust"
        let has_delete = hunks.iter().any(|h| h.op == DiffOp::Delete && h.content.contains("world"));
        let has_insert = hunks.iter().any(|h| h.op == DiffOp::Insert && h.content.contains("rust"));
        assert!(has_delete, "expected Delete hunk containing 'world', got: {hunks:?}");
        assert!(has_insert, "expected Insert hunk containing 'rust', got: {hunks:?}");
    }

    #[test]
    fn test_diff_lines_identical() {
        let hunks = diff_lines("same\ncontent\n", "same\ncontent\n");
        // Identical content should produce no hunks (grouped_ops with identical input yields 0 groups)
        assert!(hunks.is_empty(), "identical input should produce empty hunks, got: {hunks:?}");
    }

    #[test]
    fn test_diff_lines_empty() {
        let hunks = diff_lines("", "new line\n");
        assert!(!hunks.is_empty(), "adding to empty should produce hunks");
        let has_insert = hunks.iter().any(|h| h.op == DiffOp::Insert);
        assert!(has_insert, "expected Insert hunk, got: {hunks:?}");
    }
}
