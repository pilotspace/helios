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

use similar::TextDiff;

use crate::types::{DiffHunk, DiffOp};

/// Compute a line-level diff between `old` and `new`, returning structured
/// hunks grouped with up to 3 lines of context.
///
/// For identical inputs, returns an empty `Vec`.
#[must_use]
pub fn diff_lines(old: &str, new: &str) -> Vec<DiffHunk> {
    let text_diff = TextDiff::from_lines(old, new);
    let mut hunks = Vec::new();

    for group in text_diff.grouped_ops(3) {
        for op in &group {
            let (tag, old_range, new_range) = match op {
                similar::DiffOp::Equal {
                    old_index,
                    new_index,
                    len,
                } => (
                    DiffOp::Equal,
                    *old_index..*old_index + *len,
                    *new_index..*new_index + *len,
                ),
                similar::DiffOp::Delete {
                    old_index,
                    old_len,
                    new_index,
                } => (
                    DiffOp::Delete,
                    *old_index..*old_index + *old_len,
                    *new_index..*new_index,
                ),
                similar::DiffOp::Insert {
                    old_index,
                    new_index,
                    new_len,
                } => (
                    DiffOp::Insert,
                    *old_index..*old_index,
                    *new_index..*new_index + *new_len,
                ),
                similar::DiffOp::Replace {
                    old_index,
                    old_len,
                    new_index,
                    new_len,
                } => {
                    // A Replace is a Delete + Insert pair.
                    let old_content: String = text_diff.old_slices()
                        [*old_index..*old_index + *old_len]
                        .iter()
                        .copied()
                        .collect();
                    let new_content: String = text_diff.new_slices()
                        [*new_index..*new_index + *new_len]
                        .iter()
                        .copied()
                        .collect();

                    #[allow(clippy::cast_possible_truncation)]
                    {
                        hunks.push(DiffHunk {
                            op: DiffOp::Delete,
                            old_start: *old_index as u32,
                            old_count: *old_len as u32,
                            new_start: *new_index as u32,
                            new_count: 0,
                            content: old_content,
                        });
                        hunks.push(DiffHunk {
                            op: DiffOp::Insert,
                            old_start: (*old_index + *old_len) as u32,
                            old_count: 0,
                            new_start: *new_index as u32,
                            new_count: *new_len as u32,
                            content: new_content,
                        });
                    }
                    continue;
                },
            };

            let content: String = match tag {
                DiffOp::Equal | DiffOp::Delete => text_diff.old_slices()[old_range.clone()]
                    .iter()
                    .copied()
                    .collect(),
                DiffOp::Insert => text_diff.new_slices()[new_range.clone()]
                    .iter()
                    .copied()
                    .collect(),
            };

            #[allow(clippy::cast_possible_truncation)]
            hunks.push(DiffHunk {
                op: tag,
                old_start: old_range.start as u32,
                old_count: old_range.len() as u32,
                new_start: new_range.start as u32,
                new_count: new_range.len() as u32,
                content,
            });
        }
    }

    hunks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_diff_lines_change() {
        let hunks = diff_lines("hello\nworld\n", "hello\nrust\n");
        // Should have at least one hunk with a Delete for "world" and Insert for "rust"
        let has_delete = hunks
            .iter()
            .any(|h| h.op == DiffOp::Delete && h.content.contains("world"));
        let has_insert = hunks
            .iter()
            .any(|h| h.op == DiffOp::Insert && h.content.contains("rust"));
        assert!(
            has_delete,
            "expected Delete hunk containing 'world', got: {hunks:?}"
        );
        assert!(
            has_insert,
            "expected Insert hunk containing 'rust', got: {hunks:?}"
        );
    }

    #[test]
    fn test_diff_lines_identical() {
        let hunks = diff_lines("same\ncontent\n", "same\ncontent\n");
        // Identical content should produce no hunks (grouped_ops with identical input yields 0 groups)
        assert!(
            hunks.is_empty(),
            "identical input should produce empty hunks, got: {hunks:?}"
        );
    }

    #[test]
    fn test_diff_lines_empty() {
        let hunks = diff_lines("", "new line\n");
        assert!(!hunks.is_empty(), "adding to empty should produce hunks");
        let has_insert = hunks.iter().any(|h| h.op == DiffOp::Insert);
        assert!(has_insert, "expected Insert hunk, got: {hunks:?}");
    }
}
