# Phase 15 — Code Intelligence: SUMMARY

**Status:** COMPLETE
**Commits:** T1-T9 (9 commits on main)
**Date:** 2026-04-29

## Deliverables

### T1-T5 — 11 language plugins + crate scaffold
- crates/helios-treesitter/ with LanguagePlugin trait and ParserRegistry
- Plugins: Rust, TypeScript/TSX, JavaScript, Python, Go, Java, C, C++, Ruby, Swift, Kotlin (tree-sitter-kotlin-ng), Markdown (tree-sitter-md-025)
- BLAKE3 disk cache with LRU eviction (T2), shared helpers in lang/rust.rs (T3)

### T6 — FileOutline tool + async ParserRegistry
- outline_async/chunks_async/defn_at_async via spawn_blocking
- FileOutline tool in helios-tools, OnceLock<Arc<ParserRegistry>> static
- Registered in ToolRegistry::with_defaults (both profiles)
- 5 tests: FS read, scratchpad hit, plaintext fallback, traversal guard, lifecycle

### T7 — Semantic chunking in ProjectKnowledge
- ProjectKnowledge::index_file(path, content, target_tokens) in helios-memory
- code-intel optional feature gates helios-treesitter dep
- Each chunk stored as KnowledgeKind::Pattern episode
- 5 tests

### T8 — AST-aware diff in helios-vcs
- ast_block_tag + containing_symbols added to DiffHunk
- ast-diff optional feature gating helios-treesitter
- vcs_bridge::fill_ast_tags annotates hunks: single/mixed/None
- 5 tests

### T9 — Perf gates + proptest
- 10-language outline+chunks integration, proptest fuzzing, cache key invariant,
  DiskCache round-trip, 50-edit session >= 0.9 hit ratio

## Test Counts
- helios-treesitter: 73
- helios-tools: 143
- helios-memory: 135
- helios-vcs: 68 (ast-diff) / 67 (no feature)

## Status
All cargo clippy -D warnings clean; all tests green in all 4 crates.
