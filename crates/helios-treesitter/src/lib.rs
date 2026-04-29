#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![deny(clippy::await_holding_lock)]
#![warn(clippy::pedantic)]
#![allow(clippy::module_name_repetitions)]

//! `helios-treesitter` — in-process, deterministic code-intelligence facade.
//!
//! Registers tree-sitter parsers for up to 10 programming languages + Markdown
//! and exposes a unified API for:
//!
//! - **Symbol outlines** — hierarchical view of functions, types, and headings
//! - **Semantic chunking** — AST-aligned slices for memory indexing
//! - **In-file definition lookup** — `defn_at(file, byte_offset)`
//! - **AST-aware diff** — populates `ast_block_tag` in `DiffPlan` hunks
//!
//! # Feature flags
//!
//! All 10 languages + Markdown are enabled by default (`default = [...]`).
//! Size-sensitive consumers can disable grammars with `--no-default-features`.
//!
//! # Usage
//!
//! ```no_run
//! use helios_treesitter::registry::ParserRegistry;
//! use std::path::Path;
//!
//! let reg = ParserRegistry::new();
//! let src = "fn main() {}";
//! let outline = reg.outline(Path::new("main.rs"), src).expect("outline");
//! assert_eq!(outline.language.as_str(), "rust");
//! ```

pub mod cache;
pub mod error;
pub mod lang;
pub mod registry;
pub mod types;
pub mod vcs_bridge;

pub use error::{TsError, TsResult};
pub use registry::ParserRegistry;
pub use types::{AstDiff, AstHunk, Chunk, Definition, LanguageId, Outline, SymbolNode};

use tree_sitter::Tree;

// ---------------------------------------------------------------------------
// LanguagePlugin trait (canonical definition from blueprint §10)
// ---------------------------------------------------------------------------

/// Core trait that every language plugin must implement.
///
/// Implementations are compiled only when the corresponding Cargo feature is
/// active. The [`ParserRegistry`] stores plugins as `Arc<dyn LanguagePlugin>`.
///
/// # Thread safety
///
/// Implementations must be `Send + Sync + 'static`. Tree-sitter `Parser` is
/// NOT `Send`; each plugin must create a new `Parser` per `parse()` call.
pub trait LanguagePlugin: Send + Sync + 'static {
    /// The canonical language identifier (e.g., `"rust"`, `"typescript"`).
    fn id(&self) -> LanguageId;

    /// File extensions handled by this plugin (lowercase, without leading `.`).
    fn extensions(&self) -> &'static [&'static str];

    /// Parse `src` into a tree-sitter [`Tree`].
    ///
    /// # Errors
    ///
    /// Returns [`TsError::ParseFailed`] when the parser returns `None`
    /// (cancelled, out-of-memory, or language not set).
    fn parse(&self, src: &str) -> TsResult<Tree>;

    /// Build a hierarchical symbol outline from a parsed tree.
    fn outline(&self, tree: &Tree, src: &str) -> Outline;

    /// Return all in-file declarations (function and type definitions).
    fn definitions_in_file(&self, tree: &Tree, src: &str) -> Vec<Definition>;

    /// Split `src` into AST-aligned chunks of at most `target_size` bytes.
    ///
    /// Chunks must not split mid-function or mid-class. For languages without
    /// large block structures, chunks may approach `target_size` bytes.
    fn semantic_chunks(&self, tree: &Tree, src: &str, target_size: usize) -> Vec<Chunk>;

    /// Produce structural diff annotations between `before` and `after` trees.
    ///
    /// The returned [`AstDiff`] contains one [`AstHunk`] per structural change
    /// (renamed/moved/deleted symbol). Line-level hunks are annotated with the
    /// enclosing AST node kind and symbol path.
    fn diff(&self, before: &Tree, after: &Tree, src_before: &str, src_after: &str) -> AstDiff;
}
