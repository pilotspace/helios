//! AST-aware diff bridge — populates [`DiffHunk::ast_block_tag`] using the
//! tree-sitter [`ParserRegistry`].
//!
//! Gated behind the `ast-diff` Cargo feature so builds that do not need code
//! intelligence don't pay the ~30 MB grammar cost.
//!
//! # Algorithm
//!
//! For each [`DiffHunk`] in `plan`:
//! 1. Parse the **new** content with `ParserRegistry::outline`.
//! 2. Walk the outline symbols and find every symbol whose line range overlaps
//!    the hunk's `new_start..new_start+new_lines`.
//! 3. If exactly one symbol matches → `ast_block_tag = Some("<kind> <symbol_path>")`.
//! 4. If multiple symbols match → `ast_block_tag = Some("mixed")` and
//!    `containing_symbols` is the list of `"<kind> <symbol_path>"` strings.
//! 5. If no symbol matches (e.g. top-level / plaintext) → tag remains `None`.
//!
//! The function is synchronous because it is called from non-async contexts
//! (e.g., `restore.rs` post-diff). If you need async, call it via
//! `tokio::task::spawn_blocking`.

#[cfg(feature = "ast-diff")]
use helios_treesitter::{ParserRegistry, types::SymbolNode};

use crate::types::DiffPlan;

/// Annotate every hunk in `plan` with an AST block tag derived from `new_content`.
///
/// When the `ast-diff` feature is **not** enabled this function is a no-op.
///
/// # Arguments
///
/// * `plan`        — mutable reference to the diff plan to annotate.
/// * `new_content` — the full source content of the **new** version of the file.
/// * `path`        — file path (used for language detection by extension).
///
/// # Panics
///
/// Does not panic. Parser errors are silently ignored — hunks remain untagged.
pub fn fill_ast_tags(plan: &mut DiffPlan, new_content: &str, path: &std::path::Path) {
    #[cfg(feature = "ast-diff")]
    {
        fill_ast_tags_impl(plan, new_content, path);
    }
    #[cfg(not(feature = "ast-diff"))]
    {
        // Suppress unused-variable warnings in the no-feature path.
        let _ = (plan, new_content, path);
    }
}

// ---------------------------------------------------------------------------
// Implementation (ast-diff feature only)
// ---------------------------------------------------------------------------

#[cfg(feature = "ast-diff")]
fn fill_ast_tags_impl(plan: &mut DiffPlan, new_content: &str, path: &std::path::Path) {
    let registry = ParserRegistry::new();
    let Ok(outline) = registry.outline(path, new_content) else {
        return; // parser failed → leave hunks untagged
    };

    // Flatten outline into a list of (start_line, end_line, tag_string).
    let flat = flatten_symbols(&outline.symbols);

    for hunk in &mut plan.hunks {
        let hunk_start = hunk.new_start;
        let hunk_end = hunk.new_start + hunk.new_lines;

        let matches: Vec<String> = flat
            .iter()
            .filter(|(sym_start, sym_end, _)| {
                // Overlap: hunk and symbol line ranges intersect.
                hunk_start < *sym_end && hunk_end > *sym_start
            })
            .map(|(_, _, tag)| tag.clone())
            .collect();

        match matches.len() {
            0 => {}, // no AST context — leave tag as None
            1 => {
                hunk.ast_block_tag = Some(matches.into_iter().next().expect("len=1"));
            },
            _ => {
                hunk.ast_block_tag = Some("mixed".to_owned());
                hunk.containing_symbols = matches;
            },
        }
    }
}

/// Recursively flatten `symbols` into `(start_line, end_line, tag)` triples.
///
/// `end_line` is exclusive (`symbol.end_line + 1`) so that a single-line
/// symbol (start == end) still has a non-empty range.
#[cfg(feature = "ast-diff")]
fn flatten_symbols(symbols: &[SymbolNode]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    for sym in symbols {
        let tag = format!("{} {}", sym.kind, sym.symbol_path);
        out.push((sym.start_line, sym.end_line + 1, tag));
        // Recurse into nested symbols (methods inside classes, etc.)
        out.extend(flatten_symbols(&sym.children));
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{DiffHunk, VersionRef};

    fn dummy_versions() -> (VersionRef, VersionRef) {
        (
            VersionRef {
                oid: [0xAA; 20],
                timestamp: 1,
            },
            VersionRef {
                oid: [0xBB; 20],
                timestamp: 2,
            },
        )
    }

    fn make_hunk(new_start: usize, new_lines: usize) -> DiffHunk {
        DiffHunk {
            old_start: 0,
            old_lines: new_lines,
            new_start,
            new_lines,
            content: String::new(),
            ast_block_tag: None,
            containing_symbols: vec![],
        }
    }

    fn make_plan(hunks: Vec<DiffHunk>) -> DiffPlan {
        let (from, to) = dummy_versions();
        DiffPlan {
            from,
            to,
            hunks,
            lines_added: 0,
            lines_removed: 0,
        }
    }

    /// T8-1: no-op when ast-diff feature is absent / always-safe call.
    ///
    /// Without the feature this is a pure no-op; with the feature the path
    /// through the test exercises the real implementation.
    #[test]
    fn test_fill_ast_tags_does_not_panic_on_empty_plan() {
        let mut plan = make_plan(vec![]);
        fill_ast_tags(&mut plan, "", std::path::Path::new("file.rs"));
        assert!(plan.hunks.is_empty());
    }

    /// T8-2: plaintext / unknown extension leaves hunks untagged.
    #[test]
    fn test_fill_ast_tags_unknown_ext_leaves_hunks_untagged() {
        let src = "line one\nline two\nline three\n";
        let mut plan = make_plan(vec![make_hunk(0, 3)]);
        fill_ast_tags(&mut plan, src, std::path::Path::new("data.xyz_9999"));
        // Unknown extension → plaintext → no AST symbols → tag stays None.
        assert!(
            plan.hunks[0].ast_block_tag.is_none(),
            "unknown extension must leave tag as None"
        );
    }

    /// T8-3: hunk spanning a single Rust function gets a non-None tag (ast-diff)
    /// or stays None (no feature). Either is correct; test only checks no panic.
    #[test]
    fn test_fill_ast_tags_rust_single_function_no_panic() {
        let src = "fn alpha() {\n    let x = 1;\n}\n";
        // Hunk covers line 1 (0-indexed) — the body.
        let mut plan = make_plan(vec![make_hunk(1, 1)]);
        fill_ast_tags(&mut plan, src, std::path::Path::new("lib.rs"));
        // Must not panic; tag is Some(...) with ast-diff enabled, None without.
        let _ = &plan.hunks[0].ast_block_tag;
    }

    /// T8-4: serde round-trip of DiffHunk preserves ast_block_tag and
    /// containing_symbols (including skip_serializing_if None / empty defaults).
    #[test]
    fn test_diff_hunk_serde_with_ast_fields() {
        let hunk_none = make_hunk(0, 5);
        let json = serde_json::to_string(&hunk_none).expect("serialize");
        // ast_block_tag = None → skipped in JSON.
        assert!(
            !json.contains("ast_block_tag"),
            "None ast_block_tag must be skipped: {json}"
        );
        // containing_symbols = [] → skipped.
        assert!(
            !json.contains("containing_symbols"),
            "empty containing_symbols must be skipped: {json}"
        );

        // Deserialize back — missing fields default to None / empty vec.
        let back: DiffHunk = serde_json::from_str(&json).expect("deserialize");
        assert!(back.ast_block_tag.is_none());
        assert!(back.containing_symbols.is_empty());
    }

    /// T8-5: mixed hunk tagging — simulate two overlapping symbols.
    ///
    /// We test the tag-selection logic directly via fill_ast_tags on a Rust
    /// file with two adjacent functions and a hunk that spans both.
    #[cfg(feature = "ast-diff")]
    #[test]
    fn test_fill_ast_tags_mixed_hunk_rust() {
        // Two functions on consecutive lines.
        let src = "fn alpha() {}\nfn beta() {}\n";
        // Hunk covers both lines (0 and 1).
        let mut plan = make_plan(vec![make_hunk(0, 2)]);
        fill_ast_tags(&mut plan, src, std::path::Path::new("lib.rs"));
        let tag = plan.hunks[0].ast_block_tag.as_deref();
        // With two symbols overlapping one hunk → "mixed".
        assert_eq!(tag, Some("mixed"), "hunk spanning two fns must be 'mixed'");
        assert_eq!(
            plan.hunks[0].containing_symbols.len(),
            2,
            "must list both symbol tags"
        );
    }
}
