# Milestone v1.0 — Helios Studio: Summary & Roadmap Re-Ladder Proposal

**Generated:** 2026-04-29
**Author:** Project lead (Tin Dang) — drafted by Claude as PO advisor
**Status:** PROPOSAL — awaiting decision
**Sources:** `Helios_blueprint_v1.0_unified.md`, `adr/0001..0003`, `ROADMAP.md`, `STATE.md`, `UI-SPEC.md`, `PROJECT.md`

---

## 1. Where we are (honest)

| Dimension | State |
|-----------|-------|
| Milestone | v1.0 Helios Studio — executing |
| Phases planned | **18** (13 original + 5 added 2026-04-28 from unified blueprint) |
| Phases shipped | Phases 1, 4, 5, 6, 7 (?), 8, 9, 10, 11 — engine completion + sessions + BYOK + artifacts + memory surface + agent surface + MCP |
| Phases in progress | **2** (Tauri shell — design tokens), **3** (slash/mention/attach), **12** not started, **13** not started |
| Phases not planned | **14, 15, 16, 17, 18** (Workspace & VCS, Code Intel, Extensibility, Memory Recipes/ConversationId, Office Files) |
| Plans done | 61 / 87 (per STATE.md) |
| Lines of new spec on disk | UI-SPEC.md = 1735 lines, unified blueprint = ~1900 lines, 3 ADRs |
| Design system | LOCKED — shadcn/ui + Tailwind + CSS vars + Radix; 29 tokens warm dark+light; UI-SPEC.md is the binding contract |

### Honest signal

The 2026-04-28 expansion **doubled v1.0 scope** without changing the ship gate. Phases 14–18 add 6 new crates (`helios-vcs`, `helios-treesitter`, `helios-skill`, `helios-extensibility`, `helios-mcp-servers`, plus office-file modules), a 51-file ConversationId migration, tree-sitter for 10 languages, and 5 office-file pipelines. **This is not a v1.0 — it is a v1.0 + v1.5 stuffed together.**

If we ship as-currently-planned, time-to-alpha is the worst-case path. As PO, my recommendation is to **re-ladder**.

---

## 2. Architecture (locked, won't re-litigate)

These are LOCKED via ADR or unified blueprint and are not on the table:

- **ADR-0001** — Embedded engine, no sidecar in v1.0. Tauri imports Helios crates as path deps.
- **ADR-0002** — gitoxide-native artifact MVCC at `<proj>/.helios/artifacts/.git/`, distinct from user `.git/`.
- **ADR-0003** — `ConversationId` as supra-Session primitive. Re-keys `ScratchpadPort`, `MemoryPort`, `Episode`, `SessionMeta`. **51-file caller surface** — atomic per-crate cutover.
- **Loop:** Plan → Act → Verify → Reflect, mandatory in Studio mode (no `--skip-verify`).
- **Two-tier:** `TwoTierModel<Opus 4.7 Planner, Haiku 4.5 Executor>` is default.
- **Workspace primitive:** `project = folder on disk`, `.helios/` lives inside.
- **Memory:** Lunaris first-class, `MockMemoryPort` test-only.
- **Design system:** UI-SPEC.md §2 tokens, §3 motion, §6 components, §7 flows. `.pen` wins visual; blueprint wins behavior.

---

## 3. Decisions I'm asking for (the new ladder)

### Decision A — Re-ladder v1.0 into three rungs

**Proposal:** Split current "v1.0" into **v1.0 Alpha** (ship gate), **v1.0 Beta** (extensibility + memory completeness), **v1.1** (code intel + office + background).

| Rung | Phases | Theme | Ship gate |
|------|--------|-------|-----------|
| **v1.0-alpha** | 1–13 + critical slice of 14 (`.helios/` scaffold + HELIOS.md only) | "Chat → artifact → memory loop end-to-end on macOS" | Demo: open project → BYOK → chat → Markdown/code/Mermaid artifact → diff → cross-session recall via citation chip |
| **v1.0-beta** | 14 (full VCS via gitoxide) + 16 (full extensibility) + 17 (ConversationId migration + 4 recipes + compaction) | "Claude-Code parity + auditable memory" | All 7 extensibility surfaces load from `~/.helios/` and `<proj>/.helios/`; ConversationId migration green; `/compact` + `/unpack` work |
| **v1.1** | 15 (tree-sitter 10 langs) + 18 (office files DOCX/XLSX/PPTX/PDF/.ipynb) + sidecar daemon + remaining 6 recipes + Telegram + cloud sync | "Power features + off-Studio reach" | Office round-trip; AST-aware diff; daemon + schedules + Telegram |
| **v1.2** | computer use | "Drives the machine" | macOS first |

**Why:** v1.0-alpha keeps the ship gate honest (chat→artifact→memory). Office files and tree-sitter are **table-stakes for power users but not for proving the wedge**. Pushing them to v1.1 trades 4–6 weeks of shipping risk for one feature row in marketing.

**Risks of this split:**
- Marketing copy currently advertises 9 renderers + 10 langs in v1.0. Re-ladder downgrades alpha to ~4 renderers (Markdown, code, Mermaid, SVG). **Counter:** "alpha" is honest framing.
- ConversationId migration (Phase 17) is foundational for memory recipes 1–5. If we ship alpha without it, Scratchpad is keyed off SessionId and we ship tech debt. **Counter:** scope ConversationId into alpha (it's already partly in Phase 17 plan); defer the *4 new recipes* to beta.

**Alternative (B):** Hold the line — ship 18 phases as v1.0. Acceptable if we extend timeline by 6–8 weeks and accept slip risk. I do **not** recommend this.

**Alternative (C):** Cut harder — defer 14, 16, 17, 18 entirely; ship phases 1–13 as v1.0. Faster but ships without `.helios/` workspace primitive (a ADR-0001 implication) and without ConversationId — both are foundational identity decisions. I do **not** recommend this.

### Decision B — UI-SPEC.md becomes binding for every UI-touching phase

**Proposal:** Every UI plan from now forward MUST reference the relevant UI-SPEC.md section in its Source line, same protocol as ROADMAP phases 14–18 already follow. Visual deviations require an entry in UI-SPEC.md §8 Reconciliation. PRs that introduce hardcoded hex values or non-canonical token names are rejected by code review.

**Why:** UI-SPEC.md was the output of the 3-phase fork protocol (1735 lines). Without binding force it rots. With binding force, design system drift is impossible.

### Decision C — Phase 17 (ConversationId) splits into 17a and 17b

**Proposal:**
- **Phase 17a** (alpha-blocking): ConversationId newtype + ScratchpadPort re-key + Episode/SessionMeta carry conversation_id + migration test green. **Bridge `#[deprecated]` shims kept** so callers compile.
- **Phase 17b** (beta-blocking): Implement EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge recipes. Compaction policies. Citation chips for Episodes.

**Why:** ADR-0003 is locked but the 51-file cutover is not alpha-critical if `#[deprecated]` bridges work. The recipes' value is downstream of alpha demo (which uses Scratchpad + EpisodicLog only).

**Reconciliation:** ADR-0003 §Breaking Changes wording vs Phase 17 SC-1 `#[deprecated]` bridge wording — bridge wins for v1.0-alpha; clean break in v1.0-beta. **This conflict is already flagged in ROADMAP.md Phase 17 Source line and now resolved here.**

### Decision D — Phase 14 (Workspace & VCS) splits into 14a and 14b

**Proposal:**
- **Phase 14a** (alpha-blocking): `.helios/` scaffold (settings.toml, HELIOS.md, sessions/, scratchpads/, memory pointers), Open-Project dialog, file-tree sidebar toggle. **No gitoxide yet** — artifacts versioned as `current.<ext>` + `versions/<n>.<ext>` flat files.
- **Phase 14b** (beta-blocking): `crates/helios-vcs/` with gitoxide; `VersionRef` becomes commit oid; ArtifactStore migration.

**Why:** Workspace primitive is **identity** for the product (Codex-style folder-as-project). Cannot ship without it. gitoxide MVCC is a **fidelity** improvement on top — flat-file versioning is honest for alpha and gives us a migration target for beta.

**Risk:** Migration in beta means alpha users have to import flat-file artifact history into gitoxide. Mitigation: write the importer as part of 14b SC, ship in same release.

### Decision E — Phase 12 (Settings) and Phase 13 (A11y) priority order

**Proposal:** Phase 12 BEFORE Phase 13. Settings panel is required for Phase 5 (BYOK already done) configuration UX, theme switching, and first-run wizard. A11y phase comes last because it touches every shipped surface and benefits from those surfaces being stable.

**Status:** Already implied by current ROADMAP execution order. Confirming.

### Decision F — Office files (Phase 18) defer to v1.1

**Proposal:** DOCX, XLSX, PPTX, PDF, .ipynb all defer. Alpha keeps Markdown + code + Mermaid + SVG (4 of 9 renderers). Beta does NOT add them either — v1.1.

**Why:** Each office format is a multi-day integration with a Rust lib (some immature, e.g., `pptx-rs`). 5 formats × ~3 days = ~15 engineer-days. That's a milestone of its own. Bundling them into "v1.0" was over-promise from the unified blueprint expansion. Honest call: **rip them off v1.0**.

**Counter-argument from blueprint §9:** Office files are part of Pillar #3 ("Artifact CRUD + preview + diff") and Pillar #4 ("MCP + builtin tools for office files + coding"). Removing them weakens the pillars. **Counter-counter:** Pillars #3 and #4 are still proven by Markdown + code + Mermaid + SVG; office files are *breadth* not *depth*.

### Decision G — Code intelligence (Phase 15) defers to v1.1

**Proposal:** tree-sitter for 10 langs deferred. Alpha + beta use line-based diff only. AST-aware diff is a v1.1 fidelity upgrade.

**Why:** 10 language parsers, AST-aware diff, semantic chunking, in-file go-to-def. Each is non-trivial. Not on the critical path for "chat → artifact → memory."

### Decision H — Sidecar daemon (v1.1) stays in v1.1

**Proposal:** Confirm. Sidecar daemon, schedules, Telegram, cloud sync — all v1.1. ADR-0001 is locked.

---

## 4. Proposed new ROADMAP (concrete)

### v1.0-alpha (target: ~3 weeks from today, 2026-05-20)

| # | Phase | Status | Notes |
|---|-------|--------|-------|
| 1 | Engine Completion | DONE | ENG-02/05/08 carry-fwd shipped |
| 2 | Tauri Foundation & Shell | 2/3 | **Finish 02-03 design tokens** — bind to UI-SPEC.md §2 |
| 3 | Chat Composer & Streaming | 4/7 | Finish slash menu, @mention, attachments — bind to UI-SPEC.md §6 CL-3 + WF-2/3/4 |
| 4 | Session Management | DONE | |
| 5 | Model Providers (BYOK) | DONE | |
| 6 | Artifact Tools | DONE | |
| 7 | Artifact Pane & Renderers | DONE | **Scope cut:** Markdown + code + Mermaid + SVG only |
| 8 | Artifact Editing & Diff | DONE | line diff only (AST-aware → v1.1) |
| 9 | Memory Surface | DONE | |
| 10 | Agent Surface | DONE | |
| 11 | MCP Integration | DONE | |
| 12 | Settings & System | NOT STARTED | bind to UI-SPEC.md §6 SettingsHome composite |
| 13 | A11y & Onboarding | NOT STARTED | enforces UI-SPEC.md §5 contrast audit (AAA dark-only honest disclosure) |
| 14a | Workspace `.helios/` scaffold + Open-Project + HELIOS.md | NEW | flat-file artifact versioning |
| 17a | ConversationId newtype + bridge | NEW | `#[deprecated]` shims; migration test green |

**Alpha ship gate (verbatim from blueprint §1):** open project → BYOK → chat → artifact (any of Markdown/code/Mermaid/SVG) → MVCC version → per-hunk line diff → cross-session recall surfaces past artifact via citation chip → click jumps to source.

### v1.0-beta (target: ~6 weeks after alpha, 2026-07-01)

| # | Phase | Notes |
|---|-------|-------|
| 14b | gitoxide artifact MVCC | full ADR-0002; migrate alpha flat-files |
| 16 | Extensibility Surface | skills + commands + agents + hooks + plugins + output-styles + marketplace browse |
| 17b | Memory recipes 2–5 + compaction | EpisodicLog, ConversationDigest, ArtifactHistory, ProjectKnowledge; `/compact` + `/unpack` |
| Subagent runtime polish | hybrid invocation, concurrency caps |

**Beta ship gate:** Full Claude-Code parity surface loadable from `.helios/`. ConversationId clean cutover (drop `#[deprecated]` bridges). 5 of 11 memory recipes shipped. Hybrid RRF p99 ≤ 200ms verified on 10k-corpus.

### v1.1 (target: ~10 weeks after beta, 2026-09-15)

| # | Phase | Notes |
|---|-------|-------|
| 15 | Code Intelligence | tree-sitter 10 langs + Markdown text-tree + AST diff |
| 18 | Office Files + Streaming Polish | DOCX/XLSX/PPTX/PDF/.ipynb + ModelRouter polish + EngineEvent broadcast hardening |
| 19 (new) | Sidecar daemon + schedules + Telegram | per blueprint §17 |
| 20 (new) | Remaining 6 recipes + cloud sync | SemanticFacts, SkillMemory, ToolOutcomes, ErrorPatterns, UserPreferences, CrossSessionRecall |

### v1.2

Computer use per blueprint §18.

---

## 5. UI direction (binding via UI-SPEC.md)

The design system is not on the table — it shipped 2026-04-29. What's on the table is **enforcement**:

1. **UI-SPEC.md §1 conflict rule LOCKED:** `.pen` wins visual; blueprint wins behavior. PermissionMode default = `edit` (blueprint wins over `.pen` `ask`); `.pen` to be updated to match.
2. **UI-SPEC.md §5 a11y honest disclosure LOCKED:**
   - `fg-tertiary` fails AA both modes (3.55 dark / 3.36 light) → restrict to ≥18pt or non-text decoration only.
   - `accent` and `agent-blue` fail AA on light-mode body text → light-mode uses `accent-fg` on `accent` background instead.
   - AAA-aspirational on chat surface is **dark-mode only**.
3. **UI-SPEC.md §6 component matrix LOCKED:** 20 components (CL-1..CL-8 + 12 composites). Every UI plan from now references the relevant CL-X subsection.
4. **UI-SPEC.md §7 flow catalog LOCKED:** 30 WF-XX flows with Mermaid. Every UI plan that touches a flow references the WF-XX in its Source line.
5. **UI-SPEC.md §8 Reconciliation log:** add an entry for every visual deviation; PR-reviewable.

**New ROADMAP enforcement rule** (proposal): every phase plan with `**UI hint**: yes` MUST add a `**UI-SPEC**:` line listing the bound CL-X / WF-XX / §-numbers. Mirrors the existing `**Source**:` line on phases 14–18.

---

## 6. Tech debt + deferred items (carry-forward)

| Item | Source | Status | Action |
|------|--------|--------|--------|
| ENG-02 verifier-time e2e assertions | v0.1.0-alpha carry-fwd | DONE in Phase 1 | — |
| ENG-08 HELIOS.md hierarchy composer | v0.1.0-alpha carry-fwd | DONE in Phase 1 | — |
| Phase 9 TUI final UAT | v0.1.0-alpha | 96%, paused | Defer to v1.1 (TUI is not Studio's surface) |
| `helios-sdk-py` | v0.1.0-alpha | shipped, untested in Studio context | Defer test work to v1.1 |
| `helios-sdk-ts` | v0.1.0-alpha | not started | Confirm v0.2.0 defer |
| MCP-W2 stdio client | v0.1.0-alpha | shipped | — |
| ConversationId 51-file caller cutover | ADR-0003 | bridged, not migrated | Phase 17b owns clean cutover |
| Office-file size limits enforcement | unified blueprint §9 | unbuilt | Phase 18 (v1.1) |
| Marketplace publishing | unified blueprint §11 | browse-only in beta | v1.1+ |
| Plugin Wasm runtime | unified blueprint §11 | command-handler only in v1.0 | v1.1 |
| `LocalPtySandbox` macOS dev fallback | engine constraint | shipped, WARN log | — |
| PermissionMode `.pen` vs blueprint default mismatch | UI-SPEC §8 | flagged | Update `.pen` to `edit` default |
| PNG screenshot exports per WF-XX | UI-SPEC §10 | parked | One-pass via Pencil MCP after alpha ships |
| Storybook stories | UI-SPEC §10 | parked | Defer; component-level testing covers it |
| Visual regression suite | UI-SPEC §10 | parked | Defer; manual UAT for alpha |

---

## 7. Risks & mitigations

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Re-ladder feels like scope retreat | Medium | Low | Frame as "alpha = wedge proof; beta = parity"; stable ship cadence beats one big release |
| ConversationId bridges leak into v1.1 | Medium | Medium | Phase 17b SC-1 includes "drop all `#[deprecated]` bridges" as ship gate |
| gitoxide migration from flat-files breaks alpha users | Medium | High | Write importer in 14b; integration test alpha→beta upgrade path |
| Office-file deferral angers prosumer audience | Low | Medium | Honest changelog; promise v1.1 by date |
| UI-SPEC.md drift without enforcement | High | Medium | Make `**UI-SPEC**:` line mandatory in plan format; lint in `xtask` |
| Subagent runtime depends on UI shipped in P10 already | — | — | Confirmed: P10 done; P16 just wires the loader |
| Phase 12/13 hit hardcoded styles that violate token system | High | Medium | Code-review gate on hex literals; refer offenders to UI-SPEC §2 |

---

## 8. Getting started (for new contributors / future-me)

- **Run the project:** `cd studio && pnpm install && pnpm tauri dev` (Vite on `:1420`)
- **Engine tests:** `cargo test --workspace --all-features`
- **Layer check:** `cargo xtask check-layers`
- **Key directories:**
  - `crates/helios-engine/` — Plan→Act→Verify→Reflect loop
  - `crates/helios-memory/` — `LunarisPort` + recipes
  - `studio/src-tauri/` — Tauri backend (AppState, IPC, services)
  - `studio/src-ui/` — React 19 + Zustand frontend
  - `.planning/` — all design docs + ADRs
- **Where to look first:**
  - **Strategy:** `.planning/PROJECT.md`
  - **Architecture:** `.planning/Helios_blueprint_v1.0_unified.md` §6
  - **UI contract:** `.planning/UI-SPEC.md`
  - **Decisions:** `.planning/adr/0001..0003`
  - **Execution state:** `.planning/STATE.md`

---

## 9. Decisions matrix (one-glance)

| ID | Decision | Recommendation | Risk if rejected |
|----|----------|----------------|-------------------|
| A | Re-ladder v1.0 → alpha/beta | **Adopt** | Slip risk on 18-phase v1.0 |
| B | UI-SPEC.md binding for UI plans | **Adopt** | Design drift |
| C | Split Phase 17 → 17a (alpha) + 17b (beta) | **Adopt** | 51-file migration blocks alpha |
| D | Split Phase 14 → 14a (alpha scaffold) + 14b (beta gitoxide) | **Adopt** | Workspace primitive blocks alpha if 14 atomic |
| E | Phase 12 before 13 | Confirm (no change) | — |
| F | Office files (P18) → v1.1 | **Adopt** | 15 engineer-days bloat |
| G | Code intel (P15) → v1.1 | **Adopt** | 10-lang tree-sitter is non-critical-path |
| H | Sidecar (v1.1) stays | Confirm (no change) | — |

---

## 10. Asks of the project lead

1. **Approve / reject Decisions A–H above.** AskUserQuestion-style bundle: I recommend "all eight" as a package; cherry-picking weakens the ladder logic.
2. **Set alpha target date.** I propose 2026-05-20 (3 weeks). Realistic given current state.
3. **Authorize UI-SPEC enforcement rule** as a code-review gate (Decision B operationalization).
4. **Decide on alpha distribution channel.** Internal-only via signed `.dmg` from GitHub Releases? Public TestFlight-equivalent? This affects Phase 13 auto-updater scope.
5. **Decide marketing posture for office files / code intel deferral.** "Coming in v1.1" vs silent omission. I recommend explicit roadmap publication.

---

*Generated 2026-04-29 as response to "act as project lead / product owner, propose new roadmap as all decision and UI". Source-grounded against unified blueprint, ADRs 0001–0003, UI-SPEC.md, current ROADMAP.md, STATE.md. No ROADMAP.md mutation has occurred — this is a proposal awaiting decision.*
