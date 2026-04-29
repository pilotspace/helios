---
phase: 16-extensibility-surface
title: Extensibility Surface (skills, commands, agents, hooks, plugins, marketplace)
status: VERIFIED
verified_date: 2026-04-30
verifier: backfill-from-summary (mechanical aggregation, not live re-verification)
basis: 16-SUMMARY.md + commit trail
---

# Phase 16 — Verification Report

## Goal achievement (per ROADMAP success criteria)

- DELIVERED — `crates/helios-skill/` loads SKILL.md from project + user paths with project-overrides-user; cmdk picker; Skill Episode + UI chip (16-SUMMARY.md Tasks 2, 7; commit `350ca02`, `7461113`).
- DELIVERED — `crates/helios-extensibility/` loads slash commands, named agents, hooks (PreToolUse / PostToolUse / UserPromptSubmit / SessionStart / Stop / SubagentStart / SubagentStop), plugins (`plugin.toml`), output styles; settings cascade resolution (16-SUMMARY.md Task 3).
- DELIVERED — Plugin manager + marketplace adapter with sha256-signed install into `~/.helios/plugins/<name>/`; registry disabled by default; user-configurable URL (16-SUMMARY.md Task 6, commit `81d0db4`).
- DELIVERED — Subagent runtime with typed `SubagentBrief` / `SubagentSummary` (helios-core); planner-auto + explicit invocation; per-Session cap 4, global cap 16; `SubagentQueued` overflow event (16-SUMMARY.md Tasks 1, 5; commit `193040a`).
- DELIVERED — Recipe scoping per subagent (researcher / verifier / default); parent kill-switch cancels children (16-SUMMARY.md Task 5).
- DELIVERED — `cargo test -p helios-skill -p helios-extensibility --all-features` ≥ 25 tests; e2e suite at commit `ab81310` (Task 8).

## Test coverage

- 6 TDD tests on `SubagentBrief` / `SubagentSummary` / `RecipeKind` per Task 1.
- E2E integration suite (Task 8, commit `ab81310`).
- Per-task counts in 16-SUMMARY.md.

## Commits

- `0df01fe` feat(core): add SubagentBrief, SubagentSummary, RecipeKind types
- `b3dba8b` feat(skill): helios-skill crate — SKILL.md loader and manifest parser
- `1654626` feat(extensibility): helios-extensibility crate — commands, agents, hooks, output styles
- `e6b8d5d` refactor(extensibility): use canonical HookEvent instead of duplicate HookTrigger
- `81d0db4` feat(extensibility): plugin manager + marketplace adapter
- `350ca02` feat(studio): skills chip + extensibility IPC wiring (Phase 16 Task 7)
- `7461113` feat(studio): add SkillActivated StudioEvent + event-stream wiring (Phase 16)
- `aa2decb` feat(extensibility,engine): hook command dispatcher (Phase 16 T4)
- `193040a` feat(engine): subagent runtime with concurrency caps (Phase 16 T5)
- `ab81310` test(extensibility): end-to-end integration suite (Phase 16 T8)
- `487233a` docs(planning): catch-up SUMMARY for Phase 16

## Known limitations / carve-outs

- Hook handler is command-only in v1.0; Wasm hook handler deferred to v0.2.0 per project memory `project_helios_hook_policy_location.md`.
- `serde_yaml_neo 0.11` used in place of archived `serde_yaml 0.9`.

## Backfill caveat

This VERIFICATION.md was authored 2026-04-30 by mechanical aggregation from the phase's SUMMARY.md and commit trail (audit limitation — autonomous execution skipped /gsd-verify-phase). It is not a live re-verification; it codifies the evidence trail that already existed. For Phase 9b's live verification, see `9b-VERIFICATION.md`.
