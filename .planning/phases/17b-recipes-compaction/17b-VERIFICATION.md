---
phase: 17b-recipes-compaction
title: Recipes 2-5 + Compaction + Drop Bridges (v1.0-beta)
status: VERIFIED
verified_date: 2026-04-30
verifier: backfill-from-summary (mechanical aggregation, not live re-verification)
basis: 17b-SUMMARY.md + commit trail
---

# Phase 17b — Verification Report

## Goal achievement (per ROADMAP success criteria)

- DELIVERED — Bridge-drop atomic per-crate (topo-sorted helios-tui → helios-cli → helios-tools → helios-memory/engine/eval/core); `cargo clippy --workspace -- -D deprecated` passes (17b-SUMMARY.md Task 1; commits `a8f60f7`, `84c65ec`, `7744405`, `f521620`, `93a76c5`).
- DELIVERED — 4 new recipes: EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge as `helios-memory::recipes::*` with auto-write triggers and RRF hybrid scoring tests (commits `e7f3070`, `cea6c1b`, plus T4/T5 in 17b-SUMMARY.md).
- DELIVERED — Conversation compaction at >80% budget replacing oldest 50% turns with `ConversationDigest`; pinned-no-matter-what set verified; Long-running Act + Subagent compaction policies (commit `9b5a5d0`); `/compact` and `/unpack` commands (commit `d494d91`).
- DELIVERED — Citation chips render `[scratchpad:line N]`, `[ep:HLC]`, `[artifact:title#hunk]`; MemoryInspector with surrounding context (commit `3b3c0ff`).
- DELIVERED — Performance gates: hybrid RRF p99 ≤ 200 ms; consolidation freshness ≤ 60 s; scratchpad load ≤ 50 ms p95 on 10k-episode corpus (commit `d494d91`).

## Test coverage

- Per-task counts in 17b-SUMMARY.md across T1-T8.
- `cargo test -p helios-memory` aggregate at 125 passing (per Phase 20 SUMMARY which builds on 17b).

## Commits

- `a8f60f7` refactor(tui): remove #![allow(deprecated)] ADR-0003a bridge suppressor
- `84c65ec` refactor(cli): remove #![allow(deprecated)] ADR-0003a bridge suppressor
- `7744405` refactor(tools): remove deprecated bridge suppressor + migrate scratchpad call sites
- `f521620` refactor(memory,engine,eval,core): remove all MemoryPort deprecated bridge methods
- `93a76c5` fix(engine): remove unused ConversationId import from testing.rs
- `e7f3070` feat(memory): EpisodicLog recipe
- `cea6c1b` feat(memory): ConversationDigest recipe + compaction policy
- `fcd53d7` feat(memory): extract CompactionPolicy trait
- `9b5a5d0` feat(memory): Long-running Act + Subagent compaction policies
- `3b3c0ff` feat(studio): citation chips + MemoryInspector
- `d494d91` feat(memory,extensibility): perf gates + /compact + /unpack
- `71ba52b` docs(planning): catch-up SUMMARY for Phase 17b

## Known limitations / carve-outs

- One mid-stream commit `83c78e6` was reverted by `5341426` (out-of-scope linter-generated stubs). No net effect.
- Recipes 6-11 deferred to Phase 20 (v1.1).

## Backfill caveat

This VERIFICATION.md was authored 2026-04-30 by mechanical aggregation from the phase's SUMMARY.md and commit trail (audit limitation — autonomous execution skipped /gsd-verify-phase). It is not a live re-verification; it codifies the evidence trail that already existed. For Phase 9b's live verification, see `9b-VERIFICATION.md`.
