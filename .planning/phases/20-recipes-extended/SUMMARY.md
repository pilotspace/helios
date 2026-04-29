---
phase: 20-recipes-extended
status: complete
date: 2026-04-29
commits:
  - 12c8f50 feat(memory): recipe T1 — SemanticFacts — 6 tests
  - b0e4a1e feat(memory): recipe T2 — SkillMemory — 6 tests
  - 683438b feat(memory): recipe T3 — ToolOutcomes — 6 tests
  - 274033a feat(memory): recipe T4 — ErrorPatterns — 6 tests
  - df0cf06 feat(memory): recipe T5 — UserPreferences — 6 tests
  - 1b014b5 feat(memory): recipe T6 — CrossSessionRecall — 6 tests
  - a0ca91f feat(memory): T7 — ExtendedCompactor — 6 tests
  - ddaa572 feat(memory): T8 — recipes_extended integration tests — 5 tests
---

# Phase 20 — Recipes 6-11 (Extended Memory) Summary

## Outcome

Six v1.1 memory recipes shipped. Strict per-task commit isolation enforced — no T2-incident recurrence.

## Tasks delivered (8/8)

| Task | Commit | File Added | Tests |
|------|--------|------------|-------|
| T1 SemanticFacts | 12c8f50 | recipes/semantic_facts.rs | 6 |
| T2 SkillMemory | b0e4a1e | recipes/skill_memory.rs | 6 |
| T3 ToolOutcomes | 683438b | recipes/tool_outcomes.rs | 6 |
| T4 ErrorPatterns | 274033a | recipes/error_patterns.rs | 6 |
| T5 UserPreferences | df0cf06 | recipes/user_preferences.rs | 6 |
| T6 CrossSessionRecall | 1b014b5 | recipes/cross_session_recall.rs | 6 |
| T7 ExtendedCompactor | a0ca91f | compaction/extended.rs | 6 |
| T8 Integration Tests | ddaa572 | tests/recipes_extended.rs | 5 |

**Total new tests:** 47 (36 recipe unit + 6 compactor + 5 cross-recipe integration). 125 total passing.

## Design decisions carried through

- **Namespace isolation:** distinct prefix before `derive_cid()` per recipe → no CID collision across user/project IDs
- **Filter-at-read** for TTL expiry (SkillMemory) and low-score eviction (CrossSessionRecall) — no delete API on MemoryPort
- **Clock injection:** `Arc<dyn Fn() -> u64 + Send + Sync>` for deterministic TTL tests
- **Metadata key constants duplicated** in ExtendedCompactor rather than imported from private recipe modules — preserves task isolation

## Disaster Avoidance — verified

- Each recipe = exactly one new file + one additive `mod.rs` line
- `recipes/mod.rs` and `compaction/mod.rs` are append-only across all 8 commits
- No file from a prior task was modified by any later task (verified via per-commit diff review)
- Zero "cleanup" commits

## Verification

- `cargo test -p helios-memory --all-features` → 125 passing
- `cargo clippy -p helios-memory -- -D warnings` → clean
- `cargo fmt -p helios-memory --check` → clean

## Out of scope (deferred to v1.2)

- `UserId`/`SkillId` newtypes in helios-core (Phase 20 used `String`)
- User-scoped error patterns (sentinel global namespace shipped)
- Metadata predicates on `MemoryPort::recall_by_conversation` (post-filter at read time used instead)
