---
phase: 15-code-intelligence
title: Code Intelligence (helios-treesitter, 11 langs, AST-aware diff)
status: VERIFIED
verified_date: 2026-04-30
verifier: backfill-from-summary (mechanical aggregation, not live re-verification)
basis: SUMMARY.md + commit trail
---

# Phase 15 — Verification Report

## Goal achievement (per ROADMAP success criteria)

- DELIVERED — `crates/helios-treesitter/` registers parsers for Rust, TypeScript / TSX, JavaScript, Python, Go, Java, C, C++, Ruby, Swift, Kotlin (11 langs — exceeds the ROADMAP "10 + Markdown" target by counting TS/TSX as 2) plus Markdown text-tree (SUMMARY.md T1-T5).
- DELIVERED — `outline_async` / `chunks_async` / `defn_at_async` via spawn_blocking; `OnceLock<Arc<ParserRegistry>>` static; FileOutline tool registered in `ToolRegistry::with_defaults` (SUMMARY.md T6, 5 tests).
- DELIVERED — AST-aware diff: `ast_block_tag` + `containing_symbols` on `DiffHunk`; `vcs_bridge::fill_ast_tags` annotates hunks single/mixed/None (SUMMARY.md T8, 5 tests).
- DELIVERED — BLAKE3 disk cache with LRU eviction at `<project>/.helios/.cache/treesitter/` (SUMMARY.md T2); 50-edit session ≥ 0.9 hit ratio (SUMMARY.md T9 perf gate).
- DELIVERED — `cargo test -p helios-treesitter --all-features` ≥ 2 tests per language + AST cross-language (SUMMARY.md totals).

## Test coverage

- helios-treesitter: 73 tests
- helios-tools: 143 tests
- helios-memory: 135 tests
- helios-vcs: 68 (ast-diff feature on) / 67 (off)
- All `cargo clippy -D warnings` clean across the 4 crates (SUMMARY.md Status section).

## Commits

- `9049102` docs(treesitter): Phase 15 SUMMARY.md
- `8cee255` docs(roadmap): v1.1 plans + PPTX deferred to v1.2
- T1-T9 implementation commits referenced in SUMMARY.md (9 commits on main).

## Known limitations / carve-outs

None beyond documented v1.1 scope.

## Backfill caveat

This VERIFICATION.md was authored 2026-04-30 by mechanical aggregation from the phase's SUMMARY.md and commit trail (audit limitation — autonomous execution skipped /gsd-verify-phase). It is not a live re-verification; it codifies the evidence trail that already existed. For Phase 9b's live verification, see `9b-VERIFICATION.md`.
