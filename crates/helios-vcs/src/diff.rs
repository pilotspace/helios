//! Line-level diff computation using the `similar` crate (Myers algorithm).
//!
//! [`compute_diff`] takes two byte slices (old and new content) and produces
//! a [`DiffPlan`] with unified-diff-style hunks.

use similar::{ChangeTag, TextDiff};

use crate::types::{DiffHunk, DiffPlan, VersionRef};

/// Default number of context lines around each change region.
const CONTEXT_RADIUS: usize = 3;

/// Compute a line-level diff between `old` and `new` byte content.
///
/// Non-UTF-8 bytes are replaced with the Unicode replacement character
/// (lossy conversion) so the diff always operates on valid text.
///
/// # Returns
///
/// A [`DiffPlan`] with hunks in unified-diff format, plus aggregate
/// `lines_added` / `lines_removed` counts.
#[must_use]
pub fn compute_diff(old: &[u8], new: &[u8], from: VersionRef, to: VersionRef) -> DiffPlan {
    let old_text = String::from_utf8_lossy(old);
    let new_text = String::from_utf8_lossy(new);

    let text_diff = TextDiff::from_lines(old_text.as_ref(), new_text.as_ref());

    // Count insertions and deletions across all changes.
    let mut lines_added: usize = 0;
    let mut lines_removed: usize = 0;
    for change in text_diff.iter_all_changes() {
        match change.tag() {
            ChangeTag::Insert => lines_added += 1,
            ChangeTag::Delete => lines_removed += 1,
            ChangeTag::Equal => {},
        }
    }

    // Build hunks from unified diff output.
    // `similar` v3 exposes ranges via DiffOp on each hunk's ops().
    let mut udiff_builder = text_diff.unified_diff();
    let unified = udiff_builder.context_radius(CONTEXT_RADIUS);
    let hunks: Vec<DiffHunk> = unified
        .iter_hunks()
        .map(|hunk| {
            let ops = hunk.ops();
            // The hunk spans from the first op's start to the last op's end.
            let old_start = ops.first().map_or(0, |op| op.old_range().start);
            let old_end = ops.last().map_or(0, |op| op.old_range().end);
            let new_start = ops.first().map_or(0, |op| op.new_range().start);
            let new_end = ops.last().map_or(0, |op| op.new_range().end);
            DiffHunk {
                old_start,
                old_lines: old_end - old_start,
                new_start,
                new_lines: new_end - new_start,
                content: hunk.to_string(),
                ast_block_tag: None,
                containing_symbols: vec![],
            }
        })
        .collect();

    DiffPlan {
        from,
        to,
        hunks,
        lines_added,
        lines_removed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Helper: build two dummy VersionRefs for test purposes.
    fn test_versions() -> (VersionRef, VersionRef) {
        let from = VersionRef {
            oid: [0xAA; 20],
            timestamp: 100,
        };
        let to = VersionRef {
            oid: [0xBB; 20],
            timestamp: 200,
        };
        (from, to)
    }

    // ── 1. test_diff_identical_versions ──

    #[test]
    fn test_diff_identical_versions() {
        let (from, to) = test_versions();
        let content = b"line1\nline2\nline3\n";
        let plan = compute_diff(content, content, from, to);

        assert!(
            plan.hunks.is_empty(),
            "identical content should produce zero hunks"
        );
        assert_eq!(plan.lines_added, 0);
        assert_eq!(plan.lines_removed, 0);
        assert_eq!(plan.from, from);
        assert_eq!(plan.to, to);
    }

    // ── 2. test_diff_single_line_add ──

    #[test]
    fn test_diff_single_line_add() {
        let (from, to) = test_versions();
        let old = b"line1\nline2\n";
        let new = b"line1\nline2\nline3\n";
        let plan = compute_diff(old, new, from, to);

        assert_eq!(plan.lines_added, 1, "should add exactly 1 line");
        assert_eq!(plan.lines_removed, 0, "should remove no lines");
        assert!(!plan.hunks.is_empty(), "should have at least one hunk");
        // The added line should appear as "+line3" in some hunk content.
        let all_content: String = plan.hunks.iter().map(|h| h.content.clone()).collect();
        assert!(
            all_content.contains("+line3"),
            "hunk content should contain '+line3', got: {all_content}"
        );
    }

    // ── 3. test_diff_single_line_remove ──

    #[test]
    fn test_diff_single_line_remove() {
        let (from, to) = test_versions();
        let old = b"line1\nline2\nline3\n";
        let new = b"line1\nline3\n";
        let plan = compute_diff(old, new, from, to);

        assert_eq!(plan.lines_removed, 1, "should remove exactly 1 line");
        assert_eq!(plan.lines_added, 0, "should add no lines");
        let all_content: String = plan.hunks.iter().map(|h| h.content.clone()).collect();
        assert!(
            all_content.contains("-line2"),
            "hunk content should contain '-line2', got: {all_content}"
        );
    }

    // ── 4. test_diff_multi_hunk ──

    #[test]
    fn test_diff_multi_hunk() {
        let (from, to) = test_versions();
        // Create content with changes separated by >2*CONTEXT_RADIUS unchanged lines
        // so they form distinct hunks.
        let old_lines: Vec<String> = (0..20).map(|i| format!("line{i}")).collect();
        let mut new_lines = old_lines.clone();
        // Change at the beginning
        new_lines[0] = "changed-first".to_string();
        // Change near the end (far enough from line 0 to form a separate hunk)
        new_lines[19] = "changed-last".to_string();

        let old = old_lines.join("\n") + "\n";
        let new = new_lines.join("\n") + "\n";
        let plan = compute_diff(old.as_bytes(), new.as_bytes(), from, to);

        assert!(
            plan.hunks.len() >= 2,
            "changes far apart should produce ≥2 hunks, got {}",
            plan.hunks.len()
        );
        assert_eq!(plan.lines_added, 2);
        assert_eq!(plan.lines_removed, 2);
    }

    // ── 5. test_diff_complete_rewrite ──

    #[test]
    fn test_diff_complete_rewrite() {
        let (from, to) = test_versions();
        let old = b"alpha\nbeta\ngamma\n";
        let new = b"one\ntwo\nthree\nfour\n";
        let plan = compute_diff(old, new, from, to);

        assert_eq!(plan.lines_removed, 3, "all old lines removed");
        assert_eq!(plan.lines_added, 4, "all new lines added");
        assert!(!plan.hunks.is_empty());
    }

    // ── 6. test_diff_empty_to_content ──

    #[test]
    fn test_diff_empty_to_content() {
        let (from, to) = test_versions();
        let old = b"";
        let new = b"hello\nworld\n";
        let plan = compute_diff(old, new, from, to);

        assert_eq!(plan.lines_added, 2);
        assert_eq!(plan.lines_removed, 0);
        assert!(!plan.hunks.is_empty());
    }

    // ── 7. test_diff_content_to_empty ──

    #[test]
    fn test_diff_content_to_empty() {
        let (from, to) = test_versions();
        let old = b"hello\nworld\n";
        let new = b"";
        let plan = compute_diff(old, new, from, to);

        assert_eq!(plan.lines_added, 0);
        assert_eq!(plan.lines_removed, 2);
        assert!(!plan.hunks.is_empty());
    }
}
