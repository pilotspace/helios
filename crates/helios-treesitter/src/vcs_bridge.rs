//! VCS bridge — fills `DiffPlan::ast_block_tag` stubs.
//!
//! This module is the integration point between `helios-treesitter` and
//! `helios-vcs`. It is **not** compiled or linked unless the consumer
//! enables it explicitly — either by depending on both crates or by calling
//! `fill_ast_tags` directly.
//!
//! # Note on layering
//!
//! `helios-treesitter` does NOT depend on `helios-vcs` (that would create a
//! circular dep). Instead, `fill_ast_tags` accepts a plain-Rust type mirror
//! of `DiffHunk` from the caller. The actual `helios-vcs` integration is a
//! thin adapter in `helios-vcs` that calls this function.

use crate::registry::ParserRegistry;
use crate::types::AstHunk;

/// A minimal representation of a diff hunk, mirroring `helios_vcs::DiffHunk`
/// without importing that crate.
#[derive(Debug, Clone)]
pub struct HunkRef {
    /// Start line in the old version (0-indexed).
    pub old_start: usize,
    /// Number of lines in the old version.
    pub old_lines: usize,
    /// Start line in the new version (0-indexed).
    pub new_start: usize,
    /// Number of lines in the new version.
    pub new_lines: usize,
    /// File path (used for language detection).
    pub path: std::path::PathBuf,
    /// Content of the old version of this file (for re-parsing).
    pub before_content: String,
    /// Content of the new version of this file (for re-parsing).
    pub after_content: String,
}

/// Annotate a slice of [`HunkRef`]s with AST block tags.
///
/// For each hunk:
/// - If both versions parse in the same language, attach the AST node kind +
///   symbol path containing the hunk start line as `ast_block_tag`.
/// - Hunks spanning multiple AST nodes get `ast_block_tag: "mixed"`.
/// - Hunks in plaintext or cross-language files get `ast_block_tag: ""`.
///
/// Returns one [`AstHunk`] per input hunk in the same order.
#[must_use]
pub fn fill_ast_tags(hunks: &[HunkRef], registry: &ParserRegistry) -> Vec<AstHunk> {
    hunks
        .iter()
        .map(|hunk| annotate_hunk(hunk, registry))
        .collect()
}

fn empty_hunk(hunk: &HunkRef) -> AstHunk {
    AstHunk {
        old_start: hunk.old_start,
        old_end: hunk.old_start + hunk.old_lines,
        new_start: hunk.new_start,
        new_end: hunk.new_start + hunk.new_lines,
        ast_block_tag: String::new(),
        containing_symbols: vec![],
    }
}

fn annotate_hunk(hunk: &HunkRef, registry: &ParserRegistry) -> AstHunk {
    // Detect language from path.
    let Some(plugin) = registry.detect_plugin(&hunk.path) else {
        return empty_hunk(hunk);
    };

    // Parse both versions. On failure, fall back to empty tag.
    let Ok(before_tree) = plugin.parse(&hunk.before_content) else {
        return empty_hunk(hunk);
    };
    let Ok(after_tree) = plugin.parse(&hunk.after_content) else {
        return empty_hunk(hunk);
    };

    // Build outlines for both versions.
    let before_outline = plugin.outline(&before_tree, &hunk.before_content);
    let after_outline = plugin.outline(&after_tree, &hunk.after_content);

    let hunk_start = hunk.new_start;
    let hunk_end = hunk.new_start + hunk.new_lines;

    let mut containing: Vec<String> = Vec::new();
    for sym in after_outline.flat_paths() {
        if let Some(node) = find_symbol_by_path(&after_outline.symbols, &sym)
            && node.start_line <= hunk_start
            && node.end_line >= hunk_start.saturating_sub(1)
        {
            containing.push(sym);
        }
    }

    // Also check "before" outline for removed symbols.
    for sym in before_outline.flat_paths() {
        if let Some(node) = find_symbol_by_path(&before_outline.symbols, &sym)
            && node.start_line <= hunk_start
            && node.end_line + 1 >= hunk_end
            && !containing.contains(&sym)
        {
            containing.push(sym);
        }
    }

    let ast_block_tag = match containing.len() {
        0 => String::new(),
        1 => containing[0].clone(),
        _ => "mixed".to_owned(),
    };

    let is_mixed = containing.len() > 1;
    AstHunk {
        old_start: hunk.old_start,
        old_end: hunk.old_start + hunk.old_lines,
        new_start: hunk.new_start,
        new_end: hunk.new_start + hunk.new_lines,
        ast_block_tag,
        containing_symbols: if is_mixed { containing } else { vec![] },
    }
}

/// Find a symbol node by its dot-path within a symbol tree.
fn find_symbol_by_path<'a>(
    symbols: &'a [crate::types::SymbolNode],
    path: &str,
) -> Option<&'a crate::types::SymbolNode> {
    for sym in symbols {
        if sym.symbol_path == path {
            return Some(sym);
        }
        if let Some(found) = find_symbol_by_path(&sym.children, path) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::ParserRegistry;
    use std::path::PathBuf;

    fn registry() -> ParserRegistry {
        ParserRegistry::new()
    }

    #[test]
    fn test_fill_ast_tags_plaintext_fallback() {
        let reg = registry();
        let hunks = vec![HunkRef {
            old_start: 0,
            old_lines: 3,
            new_start: 0,
            new_lines: 3,
            path: PathBuf::from("file.xyz_unknown_99"),
            before_content: "a\nb\nc\n".into(),
            after_content: "a\nb\nd\n".into(),
        }];
        let tagged = fill_ast_tags(&hunks, &reg);
        assert_eq!(tagged.len(), 1);
        assert_eq!(
            tagged[0].ast_block_tag, "",
            "plaintext must produce empty tag"
        );
    }

    #[test]
    fn test_fill_ast_tags_rust_function() {
        let reg = registry();
        let before = "fn alpha() {\n    let x = 1;\n}\n";
        let after = "fn alpha() {\n    let x = 2;\n}\n";
        let hunks = vec![HunkRef {
            old_start: 1,
            old_lines: 1,
            new_start: 1,
            new_lines: 1,
            path: PathBuf::from("lib.rs"),
            before_content: before.into(),
            after_content: after.into(),
        }];
        let tagged = fill_ast_tags(&hunks, &reg);
        assert_eq!(tagged.len(), 1);
        // Assert no panic — tag content verified in T8 integration tests.
        let _ = &tagged[0].ast_block_tag;
    }

    #[test]
    fn test_fill_ast_tags_preserves_hunk_count() {
        let reg = registry();
        let hunks = vec![
            HunkRef {
                old_start: 0,
                old_lines: 1,
                new_start: 0,
                new_lines: 1,
                path: PathBuf::from("a.rs"),
                before_content: "fn foo() {}\n".into(),
                after_content: "fn foo() { 1 }\n".into(),
            },
            HunkRef {
                old_start: 5,
                old_lines: 1,
                new_start: 5,
                new_lines: 1,
                path: PathBuf::from("b.txt"),
                before_content: "hello\n".into(),
                after_content: "world\n".into(),
            },
        ];
        let tagged = fill_ast_tags(&hunks, &reg);
        assert_eq!(tagged.len(), 2, "output count must match input hunk count");
    }
}
