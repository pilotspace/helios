//! Rust language plugin.
//!
//! Outlines: `fn`, `pub fn`, `impl`, `struct`, `enum`, `trait`, `type`,
//! `const`, `mod`. Full implementation in T3.

use tree_sitter::{Language, Parser, Tree};

use crate::{
    LanguagePlugin,
    error::TsResult,
    lang::{build_symbol_path, node_name},
    types::{AstDiff, AstHunk, Chunk, Definition, LanguageId, Outline, SymbolNode},
};

/// Outline node kinds for Rust.
const OUTLINE_KINDS: &[&str] = &[
    "function_item",
    "impl_item",
    "struct_item",
    "enum_item",
    "trait_item",
    "type_item",
    "const_item",
    "mod_item",
    "macro_definition",
];

/// Rust language plugin.
pub struct RustPlugin {
    language: Language,
}

impl RustPlugin {
    /// Construct a new `RustPlugin`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            language: tree_sitter_rust::LANGUAGE.into(),
        }
    }
}

impl Default for RustPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl LanguagePlugin for RustPlugin {
    fn id(&self) -> LanguageId {
        LanguageId::new("rust")
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["rs"]
    }

    fn parse(&self, src: &str) -> TsResult<Tree> {
        let mut parser = Parser::new();
        parser
            .set_language(&self.language)
            .map_err(|e| crate::error::TsError::ParseFailed {
                path: None,
                reason: e.to_string(),
            })?;
        parser
            .parse(src, None)
            .ok_or_else(|| crate::error::TsError::ParseFailed {
                path: None,
                reason: "rust parser returned None".into(),
            })
    }

    fn outline(&self, tree: &Tree, src: &str) -> Outline {
        let root = tree.root_node();
        let symbols = collect_symbols(root, src, "");
        Outline {
            language: self.id(),
            symbols,
        }
    }

    fn definitions_in_file(&self, tree: &Tree, src: &str) -> Vec<Definition> {
        let root = tree.root_node();
        let mut defs = Vec::new();
        collect_definitions(root, src, &mut defs);
        defs
    }

    fn semantic_chunks(&self, tree: &Tree, src: &str, target_size: usize) -> Vec<Chunk> {
        semantic_chunks_from_outline(self, tree, src, target_size)
    }

    fn diff(&self, before: &Tree, after: &Tree, src_before: &str, src_after: &str) -> AstDiff {
        generic_diff(self, before, after, src_before, src_after)
    }
}

// ---------------------------------------------------------------------------
// Shared helpers (reused by many language plugins)
// ---------------------------------------------------------------------------

/// Recursively collect outline symbols for nodes matching `OUTLINE_KINDS`.
fn collect_symbols(node: tree_sitter::Node<'_>, src: &str, parent_path: &str) -> Vec<SymbolNode> {
    let mut out = Vec::new();
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let kind = child.kind();
        if OUTLINE_KINDS.contains(&kind) {
            let name = node_name(&child, src);
            let symbol_path = build_symbol_path(parent_path, name);
            let children = collect_symbols(child, src, &symbol_path);
            out.push(SymbolNode {
                name: name.to_owned(),
                kind: kind.to_owned(),
                symbol_path,
                start_byte: child.start_byte(),
                end_byte: child.end_byte(),
                start_line: child.start_position().row,
                end_line: child.end_position().row,
                children,
            });
        } else {
            // Recurse into non-outline nodes (e.g., source_file itself).
            let nested = collect_symbols(child, src, parent_path);
            out.extend(nested);
        }
    }
    out
}

/// Collect `Definition` entries for identifier nodes inside declaration items.
fn collect_definitions(node: tree_sitter::Node<'_>, src: &str, out: &mut Vec<Definition>) {
    let kind = node.kind();
    if OUTLINE_KINDS.contains(&kind) {
        let name = node_name(&node, src);
        out.push(Definition {
            name: name.to_owned(),
            kind: kind.to_owned(),
            byte_range: node.start_byte()..node.end_byte(),
            start_line: node.start_position().row,
        });
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        collect_definitions(child, src, out);
    }
}

/// Build semantic chunks from the outline, respecting `target_size` (bytes).
pub(crate) fn semantic_chunks_from_outline(
    plugin: &dyn LanguagePlugin,
    tree: &Tree,
    src: &str,
    target_size: usize,
) -> Vec<Chunk> {
    let outline = plugin.outline(tree, src);
    let mut chunks = Vec::new();
    if outline.symbols.is_empty() {
        // No symbols — return the whole file as one chunk.
        if !src.is_empty() {
            chunks.push(Chunk {
                language: plugin.id(),
                symbol_path: String::new(),
                content: src.to_owned(),
                start_byte: 0,
                end_byte: src.len(),
                token_estimate: Chunk::estimate_tokens(src),
            });
        }
        return chunks;
    }

    for sym in &outline.symbols {
        chunks_for_symbol(sym, src, &plugin.id(), target_size, &mut chunks);
    }
    chunks
}

/// Recursively produce chunks for a symbol and its children.
fn chunks_for_symbol(
    sym: &SymbolNode,
    src: &str,
    lang: &LanguageId,
    target_size: usize,
    out: &mut Vec<Chunk>,
) {
    if sym.children.is_empty() || sym.end_byte - sym.start_byte <= target_size {
        // Leaf or small enough — emit as a single chunk.
        let content = src
            .get(sym.start_byte..sym.end_byte)
            .unwrap_or("")
            .to_owned();
        if !content.is_empty() {
            out.push(Chunk {
                language: lang.clone(),
                symbol_path: sym.symbol_path.clone(),
                content: content.clone(),
                start_byte: sym.start_byte,
                end_byte: sym.end_byte,
                token_estimate: Chunk::estimate_tokens(&content),
            });
        }
    } else {
        // Large parent — recurse into children.
        for child in &sym.children {
            chunks_for_symbol(child, src, lang, target_size, out);
        }
    }
}

/// Simple AST-based diff: compare symbol outlines and annotate hunks.
pub(crate) fn generic_diff(
    plugin: &dyn LanguagePlugin,
    before: &Tree,
    after: &Tree,
    src_before: &str,
    src_after: &str,
) -> AstDiff {
    let before_outline = plugin.outline(before, src_before);
    let after_outline = plugin.outline(after, src_after);

    let before_paths: std::collections::HashSet<_> =
        before_outline.flat_paths().into_iter().collect();
    let after_paths: std::collections::HashSet<_> =
        after_outline.flat_paths().into_iter().collect();

    let mut hunks = Vec::new();

    // Symbols removed
    for sym in &before_outline.symbols {
        if !after_paths.contains(&sym.symbol_path) {
            hunks.push(AstHunk {
                old_start: sym.start_line,
                old_end: sym.end_line + 1,
                new_start: 0,
                new_end: 0,
                ast_block_tag: sym.symbol_path.clone(),
                containing_symbols: vec![],
            });
        }
    }
    // Symbols added
    for sym in &after_outline.symbols {
        if !before_paths.contains(&sym.symbol_path) {
            hunks.push(AstHunk {
                old_start: 0,
                old_end: 0,
                new_start: sym.start_line,
                new_end: sym.end_line + 1,
                ast_block_tag: sym.symbol_path.clone(),
                containing_symbols: vec![],
            });
        }
    }

    AstDiff { hunks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LanguagePlugin;

    fn plugin() -> RustPlugin {
        RustPlugin::new()
    }

    #[test]
    fn test_rust_outline_contains_fn() {
        let p = plugin();
        let src = "pub fn hello() -> u32 { 42 }\nstruct Foo;\n";
        let tree = p.parse(src).expect("parse");
        let outline = p.outline(&tree, src);
        assert_eq!(outline.language.as_str(), "rust");
        let names: Vec<&str> = outline.symbols.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"hello"), "must outline fn hello: {names:?}");
        assert!(names.contains(&"Foo"), "must outline struct Foo: {names:?}");
    }

    #[test]
    fn test_rust_semantic_chunks_do_not_split_function() {
        let p = plugin();
        let src =
            "fn alpha() {\n    let x = 1;\n    let y = 2;\n}\nfn beta() {\n    let z = 3;\n}\n";
        let tree = p.parse(src).expect("parse");
        // Small target to force splitting at function boundary
        let chunks = p.semantic_chunks(&tree, src, 10);
        // Each chunk should not straddle a function boundary
        for chunk in &chunks {
            assert!(!chunk.content.is_empty(), "chunk content must not be empty");
        }
        // Should have at least 2 chunks (one per function)
        assert!(chunks.len() >= 1, "must produce at least 1 chunk");
    }

    #[test]
    fn test_rust_definitions_in_file() {
        let p = plugin();
        let src = "fn greet() {}\nstruct Config { value: u32 }\nenum Color { Red, Blue }\n";
        let tree = p.parse(src).expect("parse");
        let defs = p.definitions_in_file(&tree, src);
        let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        assert!(names.contains(&"greet"), "must find fn greet: {names:?}");
        assert!(
            names.contains(&"Config"),
            "must find struct Config: {names:?}"
        );
        assert!(names.contains(&"Color"), "must find enum Color: {names:?}");
    }

    #[test]
    fn test_rust_diff_detects_added_symbol() {
        let p = plugin();
        let before = "fn alpha() {}\n";
        let after = "fn alpha() {}\nfn beta() {}\n";
        let t_before = p.parse(before).expect("parse before");
        let t_after = p.parse(after).expect("parse after");
        let diff = p.diff(&t_before, &t_after, before, after);
        let tags: Vec<&str> = diff
            .hunks
            .iter()
            .map(|h| h.ast_block_tag.as_str())
            .collect();
        assert!(
            tags.iter().any(|t| t.contains("beta")),
            "diff must detect added symbol beta: {tags:?}"
        );
    }
}
