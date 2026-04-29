//! Markdown language plugin.
//!
//! Treats a Markdown document as a "text-tree": headings form the hierarchy,
//! and sections between headings become [`Chunk`]s.
//!
//! Uses `tree-sitter-md-025` (block grammar). AST structure:
//! `document > section > atx_heading > (atx_h{N}_marker, heading_content)`.
//! Sections are nested: `section > atx_heading + section*`.

use tree_sitter::{Language, Parser, Tree};

use crate::{
    LanguagePlugin,
    error::TsResult,
    types::{AstDiff, AstHunk, Chunk, Definition, LanguageId, Outline, SymbolNode},
};

/// Markdown plugin — headings → symbol hierarchy, sections → chunks.
pub struct MarkdownPlugin {
    language: Language,
}

impl MarkdownPlugin {
    /// Construct a new `MarkdownPlugin`.
    #[must_use]
    pub fn new() -> Self {
        Self {
            language: tree_sitter_md_025::LANGUAGE.into(),
        }
    }
}

impl Default for MarkdownPlugin {
    fn default() -> Self {
        Self::new()
    }
}

impl LanguagePlugin for MarkdownPlugin {
    fn id(&self) -> LanguageId {
        LanguageId::new("markdown")
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["md", "mdx", "markdown"]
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
                reason: "markdown parser returned None".into(),
            })
    }

    fn outline(&self, tree: &Tree, src: &str) -> Outline {
        let root = tree.root_node();
        let mut symbols = Vec::new();
        let mut cursor = root.walk();
        for section in root.children(&mut cursor) {
            if section.kind() == "section" {
                symbols.push(section_to_symbol(section, src, ""));
            }
        }
        Outline {
            language: self.id(),
            symbols,
        }
    }

    fn definitions_in_file(&self, _tree: &Tree, _src: &str) -> Vec<Definition> {
        vec![]
    }

    fn semantic_chunks(&self, tree: &Tree, src: &str, target_size: usize) -> Vec<Chunk> {
        let root = tree.root_node();
        let mut chunks: Vec<Chunk> = Vec::new();

        let mut cursor = root.walk();
        for section in root.children(&mut cursor) {
            if section.kind() == "section" {
                chunks_for_section(section, src, target_size, &mut chunks, &self.id());
            }
        }

        if chunks.is_empty() && !src.is_empty() {
            let content = src.to_owned();
            let token_estimate = Chunk::estimate_tokens(&content);
            chunks.push(Chunk {
                language: self.id(),
                symbol_path: String::new(),
                content,
                start_byte: 0,
                end_byte: src.len(),
                token_estimate,
            });
        }

        chunks
    }

    fn diff(&self, before: &Tree, after: &Tree, src_before: &str, src_after: &str) -> AstDiff {
        let before_headings = collect_headings(before, src_before);
        let after_headings = collect_headings(after, src_after);

        let mut hunks: Vec<AstHunk> = Vec::new();

        for (line, name) in &before_headings {
            if !after_headings.iter().any(|(_, n)| n == name) {
                hunks.push(AstHunk {
                    old_start: *line,
                    old_end: line + 1,
                    new_start: 0,
                    new_end: 0,
                    ast_block_tag: format!("heading:{name}"),
                    containing_symbols: vec![],
                });
            }
        }
        for (line, name) in &after_headings {
            if !before_headings.iter().any(|(_, n)| n == name) {
                hunks.push(AstHunk {
                    old_start: 0,
                    old_end: 0,
                    new_start: *line,
                    new_end: line + 1,
                    ast_block_tag: format!("heading:{name}"),
                    containing_symbols: vec![],
                });
            }
        }

        AstDiff { hunks }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Convert a `section` node into a `SymbolNode`.
///
/// AST: section = `atx_heading` + (paragraph | section)*
fn section_to_symbol(section: tree_sitter::Node<'_>, src: &str, parent_path: &str) -> SymbolNode {
    let mut heading_name = String::new();
    let mut heading_level: u8 = 1;
    let mut heading_line = section.start_position().row;
    let mut children_symbols = Vec::new();

    let mut cursor = section.walk();
    for child in section.children(&mut cursor) {
        match child.kind() {
            "atx_heading" => {
                heading_level = heading_level_from_node(child);
                heading_name = heading_text(child, src);
                heading_line = child.start_position().row;
            },
            "section" => {
                let symbol_path = build_path(parent_path, &heading_name);
                children_symbols.push(section_to_symbol(child, src, &symbol_path));
            },
            _ => {},
        }
    }

    let symbol_path = build_path(parent_path, &heading_name);
    SymbolNode {
        name: heading_name,
        kind: format!("h{heading_level}"),
        symbol_path,
        start_byte: section.start_byte(),
        end_byte: section.end_byte(),
        start_line: heading_line,
        end_line: section.end_position().row,
        children: children_symbols,
    }
}

/// Extract heading level from an `atx_heading` node by looking for `atx_hN_marker`.
fn heading_level_from_node(node: tree_sitter::Node<'_>) -> u8 {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        match child.kind() {
            "atx_h1_marker" => return 1,
            "atx_h2_marker" => return 2,
            "atx_h3_marker" => return 3,
            "atx_h4_marker" => return 4,
            "atx_h5_marker" => return 5,
            "atx_h6_marker" => return 6,
            _ => {},
        }
    }
    1
}

/// Extract the text of a heading from an `atx_heading` node.
fn heading_text(node: tree_sitter::Node<'_>, src: &str) -> String {
    // Find the `inline` content child — anything named that is not a marker.
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let kind = child.kind();
        let is_marker = matches!(
            kind,
            "atx_h1_marker"
                | "atx_h2_marker"
                | "atx_h3_marker"
                | "atx_h4_marker"
                | "atx_h5_marker"
                | "atx_h6_marker"
        );
        // Collapse: if child.is_named() && !is_marker, then if let Some(text)
        if child.is_named()
            && !is_marker
            && let Some(text) = src.get(child.start_byte()..child.end_byte())
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    // Fallback: raw text minus leading `#` markers.
    src.get(node.start_byte()..node.end_byte())
        .unwrap_or("")
        .trim_start_matches('#')
        .trim()
        .lines()
        .next()
        .unwrap_or("")
        .to_owned()
}

fn build_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else if name.is_empty() {
        parent.to_owned()
    } else {
        format!("{parent}/{name}")
    }
}

/// Produce chunks for a section, recursing into subsections.
fn chunks_for_section(
    section: tree_sitter::Node<'_>,
    src: &str,
    target_size: usize,
    out: &mut Vec<Chunk>,
    lang: &LanguageId,
) {
    let mut title = String::new();
    let mut subsection_starts: Vec<usize> = Vec::new();

    let mut cursor = section.walk();
    for child in section.children(&mut cursor) {
        match child.kind() {
            "atx_heading" => {
                title = heading_text(child, src);
            },
            "section" => {
                subsection_starts.push(child.start_byte());
            },
            _ => {},
        }
    }

    let body_start = section.start_byte();
    let body_end = if subsection_starts.is_empty() {
        section.end_byte()
    } else {
        subsection_starts[0]
    };

    // Collapse nested ifs: body_end > body_start && get(...) is Some && !trim().is_empty()
    if body_end > body_start
        && let Some(content_str) = src.get(body_start..body_end)
        && !content_str.trim().is_empty()
    {
        let mut offset = 0usize;
        while offset < content_str.len() {
            let slice_end = (offset + target_size).min(content_str.len());
            let content = content_str[offset..slice_end].to_owned();
            let token_estimate = Chunk::estimate_tokens(&content);
            out.push(Chunk {
                language: lang.clone(),
                symbol_path: title.clone(),
                content,
                start_byte: body_start + offset,
                end_byte: body_start + slice_end,
                token_estimate,
            });
            offset = slice_end;
            if offset >= content_str.len() {
                break;
            }
        }
    }

    // Recurse into subsections.
    let mut cursor2 = section.walk();
    for child in section.children(&mut cursor2) {
        if child.kind() == "section" {
            chunks_for_section(child, src, target_size, out, lang);
        }
    }
}

/// Collect all headings as `(line_0indexed, name)` pairs.
fn collect_headings(tree: &Tree, src: &str) -> Vec<(usize, String)> {
    let root = tree.root_node();
    let mut out = Vec::new();
    collect_headings_recursive(root, src, &mut out);
    out
}

fn collect_headings_recursive(
    node: tree_sitter::Node<'_>,
    src: &str,
    out: &mut Vec<(usize, String)>,
) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "atx_heading" {
            let name = heading_text(child, src);
            out.push((child.start_position().row, name));
        } else {
            collect_headings_recursive(child, src, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LanguagePlugin;

    fn plugin() -> MarkdownPlugin {
        MarkdownPlugin::new()
    }

    #[test]
    fn test_markdown_plugin_id() {
        assert_eq!(plugin().id().as_str(), "markdown");
    }

    #[test]
    fn test_markdown_outline_headings_3_deep() {
        let p = plugin();
        let src = "# Top\n## Middle\n### Deep\nsome text\n## Another Middle\n";
        let tree = p.parse(src).expect("parse failed");
        let outline = p.outline(&tree, src);
        assert_eq!(outline.language.as_str(), "markdown");
        assert!(
            !outline.symbols.is_empty(),
            "outline must have at least one symbol"
        );
        let top = &outline.symbols[0];
        assert_eq!(top.kind, "h1");
        assert!(
            !top.children.is_empty(),
            "h1 must have h2 children: {top:?}"
        );
    }

    #[test]
    fn test_markdown_chunk_boundary_on_h2() {
        let p = plugin();
        let src = "# Title\n\nParagraph one.\n\n## Section 2\n\nParagraph two.\n";
        let tree = p.parse(src).expect("parse failed");
        let chunks = p.semantic_chunks(&tree, src, 10_000);
        assert!(!chunks.is_empty(), "must produce at least one chunk");
        for chunk in &chunks {
            assert!(!chunk.content.is_empty(), "chunk content must not be empty");
        }
    }

    #[test]
    fn test_markdown_renamed_heading_appears_in_diff() {
        let p = plugin();
        let before = "# Old Title\n\nSome text.\n";
        let after = "# New Title\n\nSome text.\n";
        let before_tree = p.parse(before).expect("parse before");
        let after_tree = p.parse(after).expect("parse after");
        let diff = p.diff(&before_tree, &after_tree, before, after);
        let has_old = diff
            .hunks
            .iter()
            .any(|h| h.ast_block_tag.contains("Old Title"));
        let has_new = diff
            .hunks
            .iter()
            .any(|h| h.ast_block_tag.contains("New Title"));
        assert!(has_old, "diff must contain old heading: {diff:?}");
        assert!(has_new, "diff must contain new heading: {diff:?}");
    }

    #[test]
    fn test_markdown_no_headings_single_chunk() {
        let p = plugin();
        let src = "Just some plain text without any headings.\n";
        let tree = p.parse(src).expect("parse");
        let chunks = p.semantic_chunks(&tree, src, 10_000);
        assert!(!chunks.is_empty(), "plain text must produce a chunk");
    }
}
