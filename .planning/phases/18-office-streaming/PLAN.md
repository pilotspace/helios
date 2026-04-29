# Phase 18 — Office Files & Streaming Polish

**Status:** Planned (v1.1)
**Author:** Tin Dang
**Date:** 2026-04-29
**Milestone:** v1.1 — Background Runtime & Sync
**Depends on:** Phase 7 (artifact pane + renderers), Phase 5 (BYOK providers), Phase 14b (gitoxide MVCC)

---

## Goal

Round out the artifact matrix with four office-file pipelines (DOCX, XLSX, PDF, .ipynb), harden
the ModelRouter with per-phase overrides, fallback chain, ProviderRateLimiter, and CostTracker,
and tighten the EngineEvent broadcast bus: drop-class invariant, `PromptComposed` audit event,
and a late-subscriber catch-up strategy via the Moon Episode log.

PPTX is **deferred** (see Decisions Required §1).

---

## Decisions Required

### Decision 1 — PPTX: DEFER to v1.2 (RECOMMENDATION: C) ⚠️ USER SIGN-OFF REQUIRED

ROADMAP Phase 18 criterion #1 names `pptx-rs / pandoc-bridge`. Neither is viable:

- `pptx-rs` is not published on crates.io and has no active maintenance signal.
- pandoc-bridge shells out to `pandoc` (external binary, heavy install, violates the
  "no LibreOffice / no external binary" posture established for this phase).
- Raw OOXML over `quick-xml` + `zip` (option A) is text-only and structurally lossy —
  shape objects, animations, embedded images are silently dropped. Structural diff becomes
  undefined for anything beyond slide text.

**Recommendation C:** omit PPTX from Phase 18. Amend ROADMAP criterion #1 to read:
  *"PPTX deferred to v1.2 pending a viable production-grade Rust crate."*

This is an **acceptance-criterion change**, not a library pick. User sign-off required before
execution begins.

### Decision 2 — .ipynb scope: reader + cell-diff now; Pyodide execution later

Blueprint criterion #1 says *".ipynb runs cells via Pyodide with diff at cell granularity"*.
Pyodide is a WASM runtime (multi-MB bundle, sandboxed eval, kernel state) — separate scope from
a file reader. Shipping it inside Phase 18 would triple LOC.

**Recommendation:** Phase 18 ships the `NbReader` (JSON parse → typed cell tree) plus
cell-granular diff. Pyodide execution ships in v1.1 as a follow-on task inside the sidecar
daemon work (the daemon's async runtime is the natural home for a WASM executor).

### Decision 3 — PDF library: `pdf-extract` over `pdfium-render` (light)

Phase 18 is read + text extraction only (no PDF write). `pdf-extract` is pure Rust, no FFI,
no bundled binary. `pdfium-render` requires a prebuilt C binary — not justified here. Known
limitation: heavily-encrypted PDFs may fail; mitigated by 30 s timeout + size guard.

**Recommendation:** `pdf-extract`.

---

## Task Breakdown

### T1 — DOCX reader + writer (`docx-rs`) [helios-tools]

**Deliverable:** `DocxReadTool` and `DocxWriteTool` implementing the `Tool` trait. `DocxReadTool`
parses DOCX via `docx-rs`, extracts typed tree (headings, paragraphs, lists, tables, basic
styles), serializes to `serde_json::Value` for agent consumption. `DocxWriteTool` accepts the
same typed tree and emits a valid DOCX. Size limit: 10 MB checked before parse.

**Crate choice:** `docx-rs` (blueprint-locked). `dotext` is read-only and unmaintained; rejected.

**Tests (≥4):**
- `docx_read_round_trips_headings_and_paragraphs`
- `docx_read_tables_extracted_as_rows`
- `docx_write_produces_parseable_output`
- `docx_read_over_size_limit_returns_error`

**Estimated LOC:** ~350

---

### T2 — XLSX reader + writer (`calamine` + `umya-spreadsheet`) [helios-tools]

**Deliverable:** `XlsxReadTool` reads cell values, formulas, and basic formatting via `calamine`.
`XlsxWriteTool` writes cell mutations via `umya-spreadsheet`. Sheet selection supported. Size
limit: 25 MB.

**Tests (≥4):**
- `xlsx_read_cell_values_and_formulas`
- `xlsx_read_multi_sheet_returns_all_sheets`
- `xlsx_write_cell_mutation_round_trips`
- `xlsx_read_over_size_limit_returns_error`

**Estimated LOC:** ~300

---

### T3 — PDF reader (`pdf-extract`) [helios-tools]

**Deliverable:** `PdfReadTool` extracts plain text per page from PDF, with a configurable
page-range filter and a hard 30 s parse timeout via `tokio::time::timeout`. Size limit: 100 MB.
Read-only; no PDF write in Phase 18.

**Tests (≥3):**
- `pdf_read_extracts_text_from_valid_pdf`
- `pdf_read_over_size_limit_returns_error`
- `pdf_read_timeout_returns_error_not_panic`

**Estimated LOC:** ~200

---

### T4 — .ipynb reader + cell-diff [helios-tools]

**Deliverable:** `NbReader` parses the `.ipynb` JSON format into a typed `Notebook` struct (cells:
code / markdown / raw, outputs, execution count, metadata). `NbDiff` computes cell-granular diff
(add / delete / modify per cell index). Both exposed as `NbReadTool`. Pyodide execution deferred
(see Decision 2). Size limit: 5 MB.

**Tests (≥4):**
- `nb_reader_parses_code_and_markdown_cells`
- `nb_reader_preserves_output_fields`
- `nb_diff_detects_cell_modification`
- `nb_reader_over_size_limit_returns_error`

**Estimated LOC:** ~250

---

### T5 — Office file size-limit middleware [helios-tools]

**Deliverable:** `FileSizeGuard` — a thin async function called before each office-tool parse.
Returns `ToolError::FileTooLarge { bytes, limit }` for over-limit files. Emits a structured
error that the Studio UI renders as a banner with "open externally" action. Shared by T1–T4.

**Tests (≥3):**
- `guard_passes_under_limit`
- `guard_rejects_over_limit_with_correct_variant`
- `guard_correct_limit_per_format`

**Estimated LOC:** ~80

---

### T6 — ModelRouter: PhaseOverrides + fallback chain [helios-provider]

**Deliverable:** `ModelRouter` struct with `TwoTierModel<P, E>` default, `PhaseOverrides` for
Plan / Act / Verify / Reflect, `fallback_chain: Vec<Arc<dyn Model>>`, and `route(phase:
Phase) -> Arc<dyn Model>`. Fallback chain consulted on `429` / `5xx`; if all fallbacks
exhausted, emit `EngineEvent::ModelExhausted`. Capability gate: refuses a tool_use-incapable
model for Act phase at router construction time (startup error, not runtime panic).

`PhaseOverrides` is loaded from `<proj>/.helios/settings.toml` and per-session model-picker
override. Config types live in `helios-core` (no I/O); router lives in `helios-provider`.

**Tests (≥4):**
- `router_routes_plan_and_reflect_to_planner`
- `router_routes_act_to_executor`
- `router_phase_override_replaces_default`
- `router_capability_gate_rejects_no_tool_use_for_act`

**Estimated LOC:** ~300

---

### T7 — ProviderRateLimiter + circuit breaker [helios-provider]

**Deliverable:** `ProviderRateLimiter` with per-provider token-bucket (tokens/min,
requests/min configurable from `settings.toml`). Circuit breaker: 3 consecutive failures opens
for 30 s; half-open after cooldown. State is `Arc<Mutex<RateLimiterState>>` — zero `.await`
while the lock is held (clippy `await_holding_lock = "deny"` must pass).

**Tests (≥4):**
- `rate_limiter_allows_within_budget`
- `rate_limiter_blocks_over_budget`
- `circuit_breaker_opens_after_3_failures`
- `circuit_breaker_half_open_after_cooldown`

**Estimated LOC:** ~280

---

### T8 — CostTracker [helios-provider / helios-engine]

**Deliverable:** `CostTracker` aggregates per-session and per-day token spend using
`ModelChunk::usage`. Surfaces `$X today · $Y session` string for the UI. Crossing
`cost_warn_threshold` emits a non-blocking `EngineEvent::CostWarning`; crossing `cost_hard_cap`
cancels the active run via `CancellationToken` and emits `EngineEvent::CostExceeded`. Both
thresholds are configurable per-project in `settings.toml`.

**Tests (≥4):**
- `cost_tracker_accumulates_per_session`
- `cost_tracker_accumulates_per_day_across_sessions`
- `cost_tracker_emits_warn_at_threshold`
- `cost_tracker_cancels_at_hard_cap`

**Estimated LOC:** ~220

---

### T9 — OpenAICompatModel [helios-provider]

**Deliverable:** `OpenAICompatModel` — a thin wrapper over the existing `OpenAIModel` with a
configurable `base_url`. This covers vLLM, LM Studio, llama.cpp, and any OpenAI-compatible
endpoint. `base_url` must not end with `/v1` (path deduplication guard). Provider registered
in `ProviderRegistry`. Settings UI already parses local-provider base URLs in `model_config.rs`;
the new type is the backend counterpart.

**Tests (≥3):**
- `compat_model_builds_with_valid_base_url` (wiremock'd)
- `compat_model_rejects_trailing_v1_in_url`
- `compat_model_streams_chunks_via_mock_server` (wiremock'd)

**Estimated LOC:** ~180

---

### T10 — EngineEvent broadcast drop-class invariant [helios-engine / helios-core]

**Deliverable:** Enforce in `EventBridge` that only `EngineEvent::TokenChunk` variants are
droppable on broadcast-channel overflow (channel capacity: 1024). All other 13+ variants
must never be dropped. Implementation: a `classify_drop_class(e: &EngineEvent) ->
DropClass` function with a non-exhaustive match; `DropClass::Droppable` for `TokenChunk` only.
Before each send, if the channel is full and the event is `NonDroppable`, use a blocking
`send_timeout` or log + return an error — never silently discard.

**Tests (≥3):**
- `token_chunk_drops_on_overflow`
- `phase_start_never_drops_on_overflow`
- `artifact_created_never_drops_on_overflow`

**Estimated LOC:** ~150

---

### T11 — `PromptComposed` event + smart-prompt audit [helios-engine]

**Deliverable:** Add `EngineEvent::PromptComposed { sources: Vec<PromptSource>, sizes: Vec<usize> }`
to the taxonomy. Emit once per phase after slot assembly (system + memory + history + user + tools).
`PromptSource` covers `System`, `Memory { recipe }`, `History`, `UserPrompt`, `Tools`.

**Tests (≥3):** `prompt_composed_emitted_per_phase`, `prompt_composed_sources_match_slot_order`,
`prompt_composed_sizes_are_byte_lengths`

**Estimated LOC:** ~120

---

### T12 — Late-subscriber catch-up via Episode log [helios-engine / helios-memory]

**Deliverable:** The 1024-slot broadcast ring cannot replay history for late subscribers. The
authoritative replay path is the Lunaris Episode log (Moon writer already persists every event).
Add `EventReplayService::replay_session(session_id, since: HlcTimestamp) -> impl Stream<Item =
EngineEvent>`. Tauri IPC reconnect handler calls this.

**Tests (≥3):** `replay_service_returns_events_in_hlc_order`, `replay_service_filters_by_session_id`,
`replay_service_empty_for_unknown_session`

**Estimated LOC:** ~200

---

### T13 — ≥40 fps chunk coalescing + measurement [helios-engine / studio IPC]

**Deliverable:** Harden the existing 16 ms frame coalescing in `EventBridge`. Add a
`ChunkCoalescer` that batches `TokenChunk` events within a 16 ms window into a single
`StudioEvent::TokenBatch { content: String }`. Add a test harness that injects 200 synthetic
`TokenChunk` events at 1 ms intervals and asserts the emitted `TokenBatch` count is ≤ 10
(coalescing ratio ≥ 20:1) and no batch arrives >25 ms late.

**Tests (≥3):**
- `coalescer_batches_within_16ms_window`
- `coalescer_emits_at_40fps_minimum`
- `coalescer_does_not_drop_content_on_coalescence`

**Estimated LOC:** ~180

---

## Dependencies

| Dependency | Provides |
|---|---|
| Phase 7 (artifact pane) | ArtifactRenderer frontend surface; office tools plug into the same renderer slot |
| Phase 5 (BYOK) | `ProviderRegistry`, `OpenAIModel` base; T9 wraps it |
| Phase 14b (gitoxide MVCC) | Office-file artifacts committed to `.helios/artifacts/.git/`; `VersionRef` needed for diff |
| Phase 17a (ConversationId) | `EngineEvent` carries `ConversationId`; must be present before T11 |
| `helios-engine` event bus (Phase 1/5) | T10–T13 harden the existing broadcast channel |

**External crates (new):**
- `docx-rs` — DOCX parse/write
- `calamine` — XLSX read
- `umya-spreadsheet` — XLSX write
- `pdf-extract` — PDF text extraction
- `serde_json` — .ipynb JSON parse (already a dep)

**No new binary/FFI deps** — all picks are pure Rust or already-linked.

---

## Test Strategy

- **Unit tests:** inline `#[cfg(test)] mod tests` in each new module; ≥3 per module.
- **Integration tests:** `crates/helios-tools/tests/office_tools_integration.rs` — round-trip
  each format with a fixture file (stored in `crates/helios-tools/tests/fixtures/`).
- **Network tests:** T9 uses `wiremock` for OpenAI-compat endpoint mocking. No live API calls
  in `cargo test`.
- **Performance test:** T13 chunk-coalescer harness in `helios-engine/benches/coalescer.rs`
  (Criterion).
- **TDD discipline:** red test first; green after implementation; clippy + fmt pass before commit. No compile-fail tests (no new typestate transitions).

---

## Integration Points

| Component | Integration |
|---|---|
| `helios-tools` registry | Register DocxRead/Write, XlsxRead/Write, PdfRead, NbRead via `ToolRegistry::register` |
| Studio artifact pane | Frontend `RendererSwitch` already selects by `artifact.kind`; add `"docx"`, `"xlsx"`, `"pdf"`, `"ipynb"` kinds |
| `model_config.rs` (Studio) | Already parses vLLM / LM Studio base URLs; T9 is the backend counterpart — no frontend change needed |
| `EngineEvent` taxonomy | T10 + T11 add `PromptComposed` + harden drop-class — both in `helios-core/src/events.rs` |
| Tauri IPC reconnect | T12 `EventReplayService` called from `ipc/schedule.rs` on reconnect |

---

## Out of Scope

- **PPTX** — deferred to v1.2 (see Decision 1).
- **Pyodide cell execution** — deferred to v1.1 sidecar daemon work (see Decision 2).
- **PDF write / edit** — blueprint marks Phase 18 PDF as "full extract / none in v1.0"; no PDF write.
- **Image extraction from PDF** — text extraction only; images deferred to v1.2.
- **DOCX track-changes / revision marks** — reads clean content only; tracked-changes deferred.
- **XLSX pivot tables / macros** — cell values only; pivot/macro support deferred.
- **Office file preview rendering in Studio** — frontend renderer is Phase 7 scope; Phase 18 ships backend tools only.
- **Merkle-chained audit log** — deferred to v0.2.0 per PROJECT.md.
- **T10 (broadcast-bus drop-class invariant)** — DEFERRED to v1.2. The `EngineEvent` broadcast channel (bounded at 1024) referenced in the original spec does not exist in the current architecture. The real event surface is `AgentEvent` in `helios-core/src/event.rs`, emitted via direct `EventSink::emit()` — a stateless one-shot path with no buffer to overflow. Building a `tokio::sync::broadcast` bus to justify the `classify_drop_class` invariant is out of Phase 18 scope; this is reframed as v1.2 engine-loop work when the bus is introduced.

---

## Acceptance Criteria

1. `DocxReadTool` / `DocxWriteTool` round-trip a ≥3-element typed OOXML tree; size limit
   enforced at 10 MB.
2. `XlsxReadTool` / `XlsxWriteTool` read cell values + formulas and write a cell mutation;
   size limit enforced at 25 MB.
3. `PdfReadTool` extracts text from a valid PDF within 30 s timeout; size limit at 100 MB.
4. `NbReadTool` parses `.ipynb` cells and produces cell-granular diff; size limit at 5 MB.
5. `ModelRouter` routes Plan/Reflect to planner, Act to executor; `PhaseOverrides` replaces the
   per-phase default; capability gate produces a startup error for tool_use-incapable models on
   Act.
6. Fallback chain on 429/5xx works end-to-end (wiremock-verified); circuit breaker opens on
   3 failures and recovers after 30 s; `ProviderRateLimiter` holds zero `.await` while locked
   (clippy enforced).
7. `CostTracker` surfaces `$X today · $Y session`; warn toast at threshold; run cancelled
   at hard cap.
8. `OpenAICompatModel` streams from a wiremock'd vLLM-style endpoint.
9. Only `TokenChunk` drops on broadcast overflow; all other `EngineEvent` variants are
   delivered or return an error — never silently discarded; verified by the T10 test harness.
10. `EngineEvent::PromptComposed` emitted once per phase, carrying sources and byte sizes.
11. `EventReplayService::replay_session` reconstructs past events from the Lunaris Episode log
    in HLC order.
12. Chunk coalescer emits ≤10 `TokenBatch` events per 200 synthetic chunks injected at 1 ms
    intervals; no batch >25 ms late.
13. `cargo clippy --workspace -- -D warnings` and `cargo fmt --check` pass; all new modules
    have `#![warn(missing_docs)]` with `///` doc comments on public items.

---

## Estimated Effort

| Task | LOC | Tests | Engineer-days |
|---|---|---|---|
| T1 DOCX read/write | ~350 | 4 | 1.5 |
| T2 XLSX read/write | ~300 | 4 | 1.5 |
| T3 PDF read | ~200 | 3 | 0.75 |
| T4 .ipynb reader + cell-diff | ~250 | 4 | 1.0 |
| T5 Size-limit middleware | ~80 | 3 | 0.25 |
| T6 ModelRouter + PhaseOverrides | ~300 | 4 | 1.25 |
| T7 ProviderRateLimiter + circuit breaker | ~280 | 4 | 1.25 |
| T8 CostTracker | ~220 | 4 | 1.0 |
| T9 OpenAICompatModel | ~180 | 3 | 0.75 |
| T10 Drop-class invariant | ~150 | 3 | 0.5 |
| T11 PromptComposed event | ~120 | 3 | 0.5 |
| T12 Late-subscriber replay | ~200 | 3 | 0.75 |
| T13 Chunk coalescing + measurement | ~180 | 3 | 0.75 |
| **Total** | **~2810** | **45** | **~11.75** |

Practical delivery at one-engineer pace with review cycles: **~3 weeks**.

---

## Risks

| Risk | Severity | Mitigation |
|---|---|---|
| `docx-rs` API surface — limited documentation; some OOXML constructs may not round-trip | Medium | Scope to headings, paragraphs, lists, tables only; fail gracefully on unknown constructs |
| `pdf-extract` failures on encrypted / malformed PDFs | Medium | 30 s timeout + `FileTooLarge` guard; return `ToolError` with advice to use external viewer |
| `umya-spreadsheet` write API changes on version bump | Low | Pin to latest stable at `cargo add` time; integration test catches regressions |
| ModelRouter `Arc<Mutex>` contention under high concurrency | Low | Limiter state is read-mostly; brief writes; clippy `await_holding_lock` prevents the worst pattern |
| Lunaris Episode log replay performance for long sessions | Medium | `EventReplayService` streams lazily; cap replay to 24 h window by default; expose `since` param |
| EngineEvent enum non-exhaustive match drift | Low | `classify_drop_class` is an exhaustive match (no `_` arm); adding a new variant forces a compile error |
