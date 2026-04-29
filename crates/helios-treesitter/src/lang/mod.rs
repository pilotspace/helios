//! Language plugin implementations.
//!
//! Each sub-module implements [`crate::LanguagePlugin`] for one language (or
//! a pair of closely related languages like C/C++, TypeScript/TSX).
//! Sub-modules are compiled only when the corresponding feature is active.

#[cfg(feature = "lang-rust")]
pub mod rust;

#[cfg(feature = "lang-typescript")]
pub mod typescript;

#[cfg(feature = "lang-javascript")]
pub mod javascript;

#[cfg(feature = "lang-python")]
pub mod python;

#[cfg(feature = "lang-go")]
pub mod go;

#[cfg(feature = "lang-java")]
pub mod java;

#[cfg(feature = "lang-c")]
pub mod c;

#[cfg(feature = "lang-cpp")]
pub mod cpp;

#[cfg(feature = "lang-ruby")]
pub mod ruby;

#[cfg(feature = "lang-swift")]
pub mod swift;

#[cfg(feature = "lang-kotlin")]
pub mod kotlin;

#[cfg(feature = "lang-markdown")]
pub mod markdown;

/// Helper: extract the name text for a node from the source bytes.
///
/// Returns `"<unnamed>"` when the node has no identifier child or when
/// the byte range is out of bounds.
pub(crate) fn node_name<'src>(node: &tree_sitter::Node<'_>, src: &'src str) -> &'src str {
    // Walk children to find an `identifier` or `name` node.
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        let kind = child.kind();
        if matches!(
            kind,
            "identifier" | "name" | "type_identifier" | "field_identifier" | "property_identifier"
        ) {
            let start = child.start_byte();
            let end = child.end_byte();
            if let Some(slice) = src.get(start..end) {
                return slice;
            }
        }
    }
    "<unnamed>"
}

/// Helper: build a `symbol_path` from an optional parent path and a local name.
pub(crate) fn build_symbol_path(parent_path: &str, name: &str) -> String {
    if parent_path.is_empty() {
        name.to_owned()
    } else {
        format!("{parent_path}::{name}")
    }
}
