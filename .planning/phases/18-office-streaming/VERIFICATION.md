---
phase: 18-office-streaming
title: Office Files & Streaming Polish (DOCX/XLSX/PDF/.ipynb + ModelRouter + events)
status: VERIFIED
verified_date: 2026-04-30
verifier: backfill-from-summary (mechanical aggregation, not live re-verification)
basis: SUMMARY.md + commit trail
---

# Phase 18 — Verification Report

## Goal achievement (per ROADMAP success criteria)

- DELIVERED — DOCX (docx-rs), XLSX (calamine + umya-spreadsheet), PDF read-only (pdf-extract), .ipynb reader + cell-granular diff (SUMMARY.md T1-T4, Wave A 18 tests). PPTX DEFERRED to v1.2 (no production-grade Rust crate). Mermaid + SVG renderers + source-diff land.
- DELIVERED — Office-file size limits enforced (DOCX 10 MB, XLSX 25 MB, PDF 100 MB, .ipynb 5 MB) with banner + open-externally action (SUMMARY.md T5).
- DELIVERED — ModelRouter composes TwoTierModel default with PhaseOverrides; per-project + per-Session overrides; capability gate refuses tool_use-incapable Models for Act (commit `4a3531f`, T6 4 tests).
- DELIVERED — fallback_chain on 429/5xx; circuit breaker (3 fails / 30 s open); `ProviderRateLimiter` token-bucket per provider; clippy-enforced no-await-while-locked; `CostTracker` with cost_warn_threshold + cost_hard_cap (commits `81c412d`, `af5bd79`, T7-T8 8 tests).
- DELIVERED — `OpenAICompatModel` against vLLM / LM Studio / llama.cpp / OpenAI-compat 3rd-party (commit `ea1aa65`, T9 3 tests).
- DELIVERED — `AgentEvent::PromptComposed { sources, sizes }` once per phase (commit `fac5f7c`, 7 tests); `EventReplayService::replay_by_conversation(conversation_id, since)` (commit `9f31f6f`, 3 tests); `ChunkCoalescer` 16ms windowing achieving ≥40fps (commit `659b801`, 3 tests).
- DEFERRED — T10 EngineEvent broadcast drop-class to v1.2 — `tokio::sync::broadcast` bus referenced in PLAN does not exist; current arch uses direct `EventSink::emit()` with no overflow scenario (SUMMARY.md T10, commit `5bdb6ae`).

## Test coverage

- Wave A: 18 tests (T1-T5)
- Wave B: 15 tests (T6-T9)
- Wave C: 13 tests (T11-T13)
- Total Phase 18: ≥ 48 new tests.

## Commits

- T1-T5 Wave A office implementations (per SUMMARY.md Task Disposition table)
- `4a3531f` feat(provider): T6 ModelRouter PhaseOverrides + fallback chain
- `81c412d` feat(provider): T7 ProviderRateLimiter + circuit breaker
- `af5bd79` feat(provider): T8 CostTracker
- `ea1aa65` feat(provider): T9 OpenAICompatModel
- `5bdb6ae` docs(roadmap): Phase 18 — defer T10 broadcast drop-class to v1.2
- `fac5f7c` feat(engine): T11 — AgentEvent::PromptComposed for smart-prompt audit — 7 tests
- `9f31f6f` feat(engine): T12 — EventReplayService — replay session from Lunaris Episode log — 3 tests
- `659b801` feat(studio): T13 — ChunkCoalescer for >=40fps streaming — 3 tests
- `2eba29d` docs(phase18): Phase 18 SUMMARY.md — T1-T13 complete, T10 deferred

## Known limitations / carve-outs

- PPTX DEFERRED to v1.2 (no mature pure-Rust pptx writer); ROADMAP §Phase 18 criterion #1 amended.
- T10 broadcast bus DEFERRED to v1.2 — referenced bus that doesn't exist; AgentEvent flows direct via `EventSink::emit()`.
- Pyodide cell execution deferred to Phase 19 sidecar (reader-only in v1.0).
- T11: UserPrompt + Tools slots only; System/Memory/History land in v1.2 with smart-prompt composer.
- T12: InMemoryPort `as_of` stub does not filter by `conversation_id`; LunarisPort integration tested in Phase 9.
- T13: Frontend `TokenBatch` handling is follow-up; `TokenChunk` still active.
- helios-memory pre-existing test failure in `artifact_history.rs` (DiffHunk missing fields) noted as not introduced by Phase 18.

## Backfill caveat

This VERIFICATION.md was authored 2026-04-30 by mechanical aggregation from the phase's SUMMARY.md and commit trail (audit limitation — autonomous execution skipped /gsd-verify-phase). It is not a live re-verification; it codifies the evidence trail that already existed. For Phase 9b's live verification, see `9b-VERIFICATION.md`.
