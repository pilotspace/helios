//! TypeScript and TSX language plugins.
//!
//! `tree-sitter-typescript` ships two grammars: `LANGUAGE_TYPESCRIPT` and
//! `LANGUAGE_TSX`. We expose them as two plugin instances sharing the same
//! outline and chunk logic.

use tree_sitter::{Language, Parser, Tree};

use crate::{
    LanguagePlugin,
    error::TsResult,
    lang::{build_symbol_path, node_name},
    types::{AstDiff, Chunk, Definition, LanguageId, Outline, SymbolNode},
};

const OUTLINE_KINDS: &[&str] = &[
    "function_declaration",
    "class_declaration",
    "interface_declaration",
    "type_alias_declaration",
    "enum_declaration",
    "method_definition",
    "arrow_function",
    "export_statement",
];

/// TypeScript (or TSX) language plugin.
pub struct TypeScriptPlugin {
    lang_id: LanguageId,
    extensions: &'static [&'static str],
    language: Language,
}

impl TypeScriptPlugin {
    /// TypeScript plugin.
    #[must_use]
    pub fn new_typescript() -> Self {
        Self {
            lang_id: LanguageId::new("typescript"),
            extensions: &["ts"],
            language: tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
        }
    }

    /// TSX plugin.
    #[must_use]
    pub fn new_tsx() -> Self {
        Self {
            lang_id: LanguageId::new("tsx"),
            extensions: &["tsx"],
            language: tree_sitter_typescript::LANGUAGE_TSX.into(),
        }
    }
}

impl LanguagePlugin for TypeScriptPlugin {
    fn id(&self) -> LanguageId {
        self.lang_id.clone()
    }

    fn extensions(&self) -> &'static [&'static str] {
        self.extensions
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
                reason: format!("{} parser returned None", self.lang_id),
            })
    }

    fn outline(&self, tree: &Tree, src: &str) -> Outline {
        Outline {
            language: self.id(),
            symbols: collect_symbols(tree.root_node(), src, ""),
        }
    }

    fn definitions_in_file(&self, tree: &Tree, src: &str) -> Vec<Definition> {
        let mut defs = Vec::new();
        collect_definitions(tree.root_node(), src, &mut defs);
        defs
    }

    fn semantic_chunks(&self, tree: &Tree, src: &str, target_size: usize) -> Vec<Chunk> {
        crate::lang::rust::semantic_chunks_from_outline(self, tree, src, target_size)
    }

    fn diff(&self, before: &Tree, after: &Tree, src_before: &str, src_after: &str) -> AstDiff {
        crate::lang::rust::generic_diff(self, before, after, src_before, src_after)
    }
}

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
            out.extend(collect_symbols(child, src, parent_path));
        }
    }
    out
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_typescript_outline_function() {
        let p = TypeScriptPlugin::new_typescript();
        let src = "function greet(name: string): string { return `Hello ${name}`; }\n";
        let tree = p.parse(src).expect("parse");
        let outline = p.outline(&tree, src);
        assert_eq!(outline.language.as_str(), "typescript");
        assert!(
            !outline.symbols.is_empty(),
            "must outline at least one symbol"
        );
    }

    #[test]
    fn test_tsx_plugin_id() {
        let p = TypeScriptPlugin::new_tsx();
        assert_eq!(p.id().as_str(), "tsx");
        assert!(p.extensions().contains(&"tsx"));
    }

    #[test]
    fn test_typescript_chunks_non_empty() {
        let p = TypeScriptPlugin::new_typescript();
        let src = "function foo(): void { const x = 1; }\nclass Bar { method() {} }\n";
        let tree = p.parse(src).expect("parse");
        let chunks = p.semantic_chunks(&tree, src, 10_000);
        assert!(!chunks.is_empty(), "must produce at least one chunk");
        assert_eq!(chunks[0].language.as_str(), "typescript");
    }

    #[test]
    fn test_typescript_definitions_in_file() {
        let p = TypeScriptPlugin::new_typescript();
        let src = "interface IUser { name: string; }\ntype UserId = string;\n";
        let tree = p.parse(src).expect("parse");
        let defs = p.definitions_in_file(&tree, src);
        let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        assert!(
            names
                .iter()
                .any(|n| n.contains("IUser") || n.contains("interface")),
            "must find IUser definition: {names:?}"
        );
    }
}
