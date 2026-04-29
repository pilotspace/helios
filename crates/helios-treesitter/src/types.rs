//! Core domain types for the code-intelligence facade.
//!
//! These types form the public API surface:
//! - [`LanguageId`] — canonical language identifier
//! - [`SymbolNode`] — one node in a file's symbol hierarchy
//! - [`Outline`] — complete symbol tree for a file
//! - [`Chunk`] — AST-aligned content slice for memory indexing
//! - [`Definition`] — in-file declaration location
//! - [`AstDiff`] — AST-aware diff result annotating line hunks

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// LanguageId
// ---------------------------------------------------------------------------

/// Canonical language identifier.
///
/// Constructed from a file extension or explicit name. The `plaintext`
/// variant is used when no plugin matches the extension.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LanguageId(String);

impl LanguageId {
    /// Create a `LanguageId` from a string slice.
    #[must_use]
    pub fn new(s: impl Into<String>) -> Self {
        Self(s.into())
    }

    /// The plaintext fallback language id.
    #[must_use]
    pub fn plaintext() -> Self {
        Self("plaintext".into())
    }

    /// Return the inner string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Return `true` if this is the plaintext fallback.
    #[must_use]
    pub fn is_plaintext(&self) -> bool {
        self.0 == "plaintext"
    }
}

impl std::fmt::Display for LanguageId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<&str> for LanguageId {
    fn from(s: &str) -> Self {
        Self::new(s)
    }
}

// ---------------------------------------------------------------------------
// SymbolNode
// ---------------------------------------------------------------------------

/// A single symbol (function, type, heading, …) in a file's outline.
///
/// Symbols form a tree — `children` holds nested symbols (e.g., methods
/// inside a class, nested functions, sub-headings in a Markdown doc).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SymbolNode {
    /// Short display name (e.g., `"parse"`, `"Parser"`, `"## Usage"`).
    pub name: String,
    /// Tree-sitter node kind (e.g., `"function_item"`, `"class_declaration"`).
    pub kind: String,
    /// Fully-qualified dot-path from the root (e.g., `"Parser::parse"`).
    pub symbol_path: String,
    /// Byte offset in the source where the symbol starts.
    pub start_byte: usize,
    /// Byte offset in the source where the symbol ends (exclusive).
    pub end_byte: usize,
    /// 0-indexed start line.
    pub start_line: usize,
    /// 0-indexed end line (inclusive).
    pub end_line: usize,
    /// Nested symbols (methods inside a class, fields inside a struct, etc.).
    pub children: Vec<SymbolNode>,
}

impl SymbolNode {
    /// Compute the depth of this node's subtree (leaf = 1).
    #[must_use]
    pub fn depth(&self) -> usize {
        if self.children.is_empty() {
            1
        } else {
            1 + self.children.iter().map(Self::depth).max().unwrap_or(0)
        }
    }
}

// ---------------------------------------------------------------------------
// Outline
// ---------------------------------------------------------------------------

/// Complete symbol outline for a single file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Outline {
    /// Language that produced this outline.
    pub language: LanguageId,
    /// Top-level symbols in file order.
    pub symbols: Vec<SymbolNode>,
}

impl Outline {
    /// Flatten the outline into a depth-first pre-order list of symbol paths.
    #[must_use]
    pub fn flat_paths(&self) -> Vec<String> {
        let mut out = Vec::new();
        for sym in &self.symbols {
            Self::collect_paths(sym, &mut out);
        }
        out
    }

    fn collect_paths(sym: &SymbolNode, out: &mut Vec<String>) {
        out.push(sym.symbol_path.clone());
        for child in &sym.children {
            Self::collect_paths(child, out);
        }
    }
}

// ---------------------------------------------------------------------------
// Chunk
// ---------------------------------------------------------------------------

/// A contiguous slice of source content aligned to AST boundaries.
///
/// Used by the memory indexing recipe to avoid splitting mid-function.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Chunk {
    /// Language of the source file.
    pub language: LanguageId,
    /// Dot-path of the enclosing symbol (empty string for file-level chunks).
    pub symbol_path: String,
    /// The source text of this chunk.
    pub content: String,
    /// Byte offset of the first character in the source (inclusive).
    pub start_byte: usize,
    /// Byte offset past the last character in the source (exclusive).
    pub end_byte: usize,
    /// Rough token count estimate (`content.len() / 4`).
    pub token_estimate: usize,
}

impl Chunk {
    /// Compute the token estimate from raw content length.
    ///
    /// Uses `len / 4` — a conservative approximation that does not require
    /// a tokenizer dependency in this crate.
    #[must_use]
    pub fn estimate_tokens(content: &str) -> usize {
        (content.len() / 4).max(1)
    }
}

// ---------------------------------------------------------------------------
// Definition
// ---------------------------------------------------------------------------

/// An in-file declaration location returned by `defn_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Definition {
    /// The identifier name.
    pub name: String,
    /// Tree-sitter kind of the declaration node.
    pub kind: String,
    /// Byte range `[start, end)` of the declaration in the source.
    pub byte_range: std::ops::Range<usize>,
    /// 0-indexed start line.
    pub start_line: usize,
}

// ---------------------------------------------------------------------------
// AstDiff
// ---------------------------------------------------------------------------

/// AST-aware diff result produced by `LanguagePlugin::diff`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstDiff {
    /// Per-hunk structural annotations.
    pub hunks: Vec<AstHunk>,
}

/// Structural annotation for one line-diff hunk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AstHunk {
    /// Start line of the hunk in the "before" version (0-indexed).
    pub old_start: usize,
    /// End line of the hunk in the "before" version (0-indexed, exclusive).
    pub old_end: usize,
    /// Start line of the hunk in the "after" version (0-indexed).
    pub new_start: usize,
    /// End line of the hunk in the "after" version (0-indexed, exclusive).
    pub new_end: usize,
    /// Primary AST block tag:
    /// - A symbol path like `"fn process_events"` when the hunk falls inside a
    ///   single top-level AST node.
    /// - `"mixed"` when the hunk spans multiple AST nodes.
    /// - `""` when neither version parsed successfully (plaintext fallback).
    pub ast_block_tag: String,
    /// Populated when `ast_block_tag == "mixed"` — the set of symbol paths
    /// that overlap with the hunk.
    pub containing_symbols: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_language_id_roundtrip() {
        let id = LanguageId::new("rust");
        assert_eq!(id.as_str(), "rust");
        assert!(!id.is_plaintext());

        let plain = LanguageId::plaintext();
        assert!(plain.is_plaintext());
        assert_eq!(plain.to_string(), "plaintext");
    }

    #[test]
    fn test_symbol_node_hierarchy_depth() {
        let leaf = SymbolNode {
            name: "leaf".into(),
            kind: "function_item".into(),
            symbol_path: "MyStruct::leaf".into(),
            start_byte: 0,
            end_byte: 10,
            start_line: 0,
            end_line: 1,
            children: vec![],
        };
        assert_eq!(leaf.depth(), 1, "leaf node depth must be 1");

        let parent = SymbolNode {
            name: "parent".into(),
            kind: "impl_item".into(),
            symbol_path: "MyStruct".into(),
            start_byte: 0,
            end_byte: 100,
            start_line: 0,
            end_line: 10,
            children: vec![leaf],
        };
        assert_eq!(parent.depth(), 2, "parent with one child must be depth 2");
    }

    #[test]
    fn test_chunk_token_estimate() {
        // 400 characters / 4 = 100 tokens
        let s = "a".repeat(400);
        assert_eq!(Chunk::estimate_tokens(&s), 100);

        // Empty string gets clamped to 1
        assert_eq!(Chunk::estimate_tokens(""), 1);
    }

    #[test]
    fn test_ast_diff_structural_vs_mixed() {
        let structural = AstHunk {
            old_start: 0,
            old_end: 5,
            new_start: 0,
            new_end: 6,
            ast_block_tag: "fn process_events".into(),
            containing_symbols: vec![],
        };
        assert_ne!(structural.ast_block_tag, "mixed");

        let mixed = AstHunk {
            old_start: 5,
            old_end: 15,
            new_start: 6,
            new_end: 16,
            ast_block_tag: "mixed".into(),
            containing_symbols: vec!["fn foo".into(), "fn bar".into()],
        };
        assert_eq!(mixed.ast_block_tag, "mixed");
        assert_eq!(mixed.containing_symbols.len(), 2);
    }
}
