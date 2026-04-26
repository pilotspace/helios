# Helios — References & Primary-Source Map

**Status:** authoritative. **Supersedes** `blueprint.md` and `baseplan/STAGE_*` (both historical snapshots). Overrides any drift between planning docs and reference-codebase / upstream-dep reality.
**Owner:** project lead. **Last verified:** 2026-04-21 against sibling repos at `../lunaris`, `../moon`, `../claude-code`, plus CubeSandbox (TencentCloud, GitHub).

This document is the authoritative primary-source map for every phase of Helios. After the 2026-04-21 memory-first pivot, Helios is no longer a "Claude Code clone in Rust" — it is a memory-first agent harness built on Lunaris + Moon + CubeSandbox that **references** Claude Code for specific correctness invariants (`saw_tool_use_block`, `:ping` keepalive, typestate session pattern) without inheriting its DNA. This document captures: (a) what Lunaris / Moon / CubeSandbox actually ship, (b) the correctness invariants we inherit from claude-code, (c) dependency pinning rules, (d) scope-risk flags for the keystone phases. Read before starting any phase — it short-circuits a class of compile errors and wasted-research loops.

**What changed from the pre-pivot version:** §1–§4 still hold — they describe what the substrate ships, and the substrate hasn't moved. §5 has been updated to reflect the new memory-first scope (original recommendations about MSRV/blueprint-addendum/stage-splits are absorbed into PROJECT.md decisions or obsolete post-pivot). New §6 captures CubeSandbox as the Day-0 sandbox backend per user directive 2026-04-21.

---

## 1. Cargo workspace dependencies — blueprint §3 pins are wrong

### 1.1 Lunaris path and crate name

**Blueprint §3, lines 117–120:**
```toml
lunaris               = { version = "0.1", path = "../lunaris/crates/lunaris-core" }
lunaris-storage-pg    = { version = "0.1", path = "../lunaris/crates/lunaris-storage-pg" }
lunaris-storage-moon  = { version = "0.1", path = "../lunaris/crates/lunaris-storage-moon" }
```

**Reality (verified in `/Users/tindang/workspaces/tind-repo/lunaris/Cargo.toml` workspace members):**
- `lunaris` facade crate lives at `crates/lunaris/` (not `crates/lunaris-core/`). Its `lib.rs` literally says: *"the higher-level `Lunaris` handle … is what Helios uses."*
- Postgres storage crate is named `lunaris-storage-postgres` (not `lunaris-storage-pg`).
- Version is `0.0.1`, not `0.1`.

**Correct pin for Helios workspace `Cargo.toml`:**
```toml
lunaris                   = { path = "../lunaris/crates/lunaris" }
lunaris-core              = { path = "../lunaris/crates/lunaris-core" }   # only if low-level types needed
lunaris-storage-moon      = { path = "../lunaris/crates/lunaris-storage-moon" }
lunaris-storage-postgres  = { path = "../lunaris/crates/lunaris-storage-postgres" }
```

`helios-memory` (Stage 03 / Stage 13) depends on the `lunaris` facade only. Storage impls are wired at runtime by Lunaris itself — Helios never touches `lunaris-storage-*` directly.

### 1.2 Moon is NOT consumed as a Rust dep

**Blueprint implication (§3 + §15):** Moon is consumed via `lunaris-storage-moon`.

**Reality** (`/Users/tindang/workspaces/tind-repo/moon/Cargo.toml`):
- Moon is a single `[package] name = "moon"` crate (not a workspace). Has `[[bin]]` plus an `src/lib.rs` public surface.
- **Edition 2024, MSRV 1.94** — would force Helios's MSRV/edition floor upward if embedded as a library.
- `lunaris-storage-moon` talks to Moon over the Redis-compatible TCP protocol — **wire protocol, not Rust ABI**. This decouples compile targets.

**Action:** Helios never lists `moon = { path = "../moon" }`. Document this in `helios-memory/README.md` when Stage 03 lands.

### 1.3 MSRV + edition bump

**Blueprint §3, lines 81–82:** `rust-version = "1.83"`, `edition = "2021"`.

**Reality:** Lunaris and Moon both require `rust-version = "1.94"` + `edition = "2024"`. Helios inherits lunaris types transitively (e.g. `Episode`, `Hlc`, `Lsn`), so **Helios's MSRV floor is `1.94`** and the cleanest edition pin is `2024`.

**Applied:**
- `rust-toolchain.toml` → `channel = "1.94"`
- `rustfmt.toml` → `edition = "2024"`
- `clippy.toml` → `msrv = "1.94"`
- `CLAUDE.md` records both.

### 1.4 Version pins in blueprint §3 are snapshots — use latest stable

**Directive (per user instruction):** do not copy blueprint's specific version numbers. At STAGE_00, run `cargo add <crate>` (which resolves to the newest semver-compatible release) for every workspace dep. Exceptions:

- `lunaris*` — path deps, no version needed.
- `pyo3` / `pyo3-async-runtimes` — bump in lockstep with `maturin` CLI version recorded in `crates/helios-sdk-py/pyproject.toml`.
- `napi` / `napi-derive` — bump in lockstep with the `@napi-rs/cli` version in `crates/helios-sdk-ts/package.json`.

`cargo audit` must pass on every PR that touches `Cargo.lock`. Add to CI in Stage 09 or earlier.

---

## 2. Lunaris API gaps — blueprint §15 over-promises

**Blueprint §15, lines 1211–1230** writes code like `lunaris.recent_turns(sid, 50).await` and `Episode::user_turn(sid, text)` as if these are public methods. They don't exist.

**Post-trace pointer:** the authoritative reconciliation of every symbol used in Phase 2 code lives in `.planning/architect/traces/lunaris-scratchpad-trace.md` (§5 drift table) and is restated in `.planning/architect/IMPLEMENTATION_NOTES.md` Phase 2. If any row below disagrees with the trace, **trust the trace**.

**Verified gaps** (source: `lunaris/crates/lunaris/src/` — Explore + component-tracer agents, Read verified against `crates/lunaris/src/recall/builder.rs` and `crates/lunaris-retrievers/src/*`):

| Blueprint symbol | Exists? | Reality |
|---|---|---|
| `lunaris::Lunaris` handle | ✅ yes | `crates/lunaris/src/handle.rs:42` |
| `lunaris::Episode` struct | ✅ yes | `crates/lunaris-core/src/primitives.rs:16` |
| `lunaris.ingest(ep).await -> Lsn` | ✅ yes | `crates/lunaris/src/ingest.rs:72` |
| `RetrievalBuilder::k(n)` | ❌ no | The method is **`.top(n)`** at `crates/lunaris/src/recall/builder.rs:162`. `.k()` does not exist. |
| `RetrievalBuilder::filter_session_scope(sid)` | ❌ no | Use `.filter_str("source LIKE 'helios:fs/<sid>/%'")` on the builder, or `.filter(Expr::...)` for structured expressions. |
| `RetrievalBuilder::fuse_rrf(k)` | ❌ no | RRF fusion lives on the **Retriever operator tree**, not the builder: `Vector.and(Keyword).fuse_rrf(60)` (see `lunaris-retrievers/src/fuse.rs`). The builder composes `.retrieve(operator).top(n).rerank(...)`. |
| `RetrievalBuilder::rerank(rr)` | ✅ yes | `crates/lunaris/src/recall/builder.rs` — `BgeRerankerV2M3` is the default impl via candle. |
| `RetrievalBuilder::as_of(hlc)` | ✅ yes | Time-travel retrieval exists on the builder. Also exposed via `HeliosScratchpad::as_of`. |
| `Lunaris::recall_with_degraded_check(retriever)` | ✅ yes | Returns `(Vec<Hit>, bool)` where `bool` is the backpressure signal. `HeliosScratchpad::read/grep` use this internally — adapters surface degradation via `MemoryPort::Snapshot::degraded` so Plan phase can decide to re-plan with less context. |
| `Episode::user_turn(sid, text)` | ❌ no | No such factory. Use struct literal. See **HeliosScratchpad pattern** below. |
| `Episode::assistant_turn(sid, msg)` | ❌ no | Same — construct Episode manually. |
| `Episode::tool_result(sid, r)` | ❌ no | Same. |
| `Episode::new_scratchpad(source, content, sid)` | ❌ no | HeliosScratchpad already wraps this — use the recipe, don't reinvent. |
| `lunaris.recent_turns(sid, n)` | ❌ no | No per-session recent-N method. Build via `recall() + filter_str("source LIKE 'helios:fs/<sid>/%'") + order by HLC desc`. |
| `lunaris.consolidate(sid)` | ❌ no | Consolidation is pipeline-scoped (global toggle via `ConsolidatorPipelineHandle::enable()`), not per-session. Helios schedules consolidation by emitting events onto Lunaris's `__lunaris_consolidate__` topic. |
| `lunaris.fetch_final_assistant(sid)` | ❌ no | Build via `recall()` with role filter + top-1. |

### 2.1 Use `lunaris::recipes::HeliosScratchpad`

**This is the crucial finding.** Lunaris already ships a pre-built v0 recipe for Helios at `lunaris/crates/lunaris/src/recipes/helios_scratchpad.rs`. Public API (≤50 LOC surface, enforced by `HELIOS-01` unit test):

```rust
HeliosScratchpad::new(lunaris: Arc<Lunaris>, session_id: &str) -> Self
scratchpad.write(path, content).await             // => ingest Episode under helios:fs/<sid>/<path>
scratchpad.read(path).await                       // => recall + concatenate chunks
scratchpad.edit(path, _old, new).await            // => plain write; MVCC supersedes
scratchpad.grep(pattern, k).await                 // => hybrid Vector+BM25+RRF+rerank, scoped
scratchpad.ls(prefix?).await                      // => storage().scan_range
scratchpad.forget().await                         // => Lunaris::forget(ScopeSpec::BySource)
scratchpad.as_of(hlc).await -> AsOfScratchpad<'_> // => time-travel view
```

**Action for STAGE_04:** the `Read`, `Write`, `Edit`, `MultiEdit`, `Grep`, `Glob` tools must delegate to `HeliosScratchpad`, not re-implement episode construction. This keeps Helios aligned with Lunaris's MVCC semantics and inherits any future Lunaris improvements for free.

**Action for STAGE_03:** `InMemoryPort` (the fake) still stands as a development-time substitute. `LunarisPort` (Stage 13) is no longer a `todo!()` — it wraps a `HeliosScratchpad` plus calls `lunaris.recall()` for `build_context`. Shrink the Stage 13 scope accordingly.

### 2.2 Compaction semantics differ

Blueprint §5.2 triggers `memory.compact(sid)` on `StopReason::MaxTokens`. Since Lunaris has no per-session `consolidate`, the adapter should either:

- **Short path (v0):** Emit a consolidate-request event onto Lunaris's topic and rebuild `build_context` immediately. Consolidator worker catches up asynchronously.
- **Long path (v1):** Helios runs its own LLM summarizer (via the separate `summarizer` model instance already planned in Stage 03) to produce a synthetic summary message, demote oldest turns, and let Lunaris's global consolidation handle durable fact promotion in the background.

Go with the **short path** in Stage 08. Record this as ADR-001 when `docs/adr/` lands.

---

## 3. Claude Code drop-in compatibility — blueprint shapes need more fidelity

Verified against `/Users/tindang/workspaces/tind-repo/claude-code/`.

> **Scope note (post-2026-04-21 pivot):** §3.1 – §3.4 describe Claude-Code wire / hook / settings shapes that were load-bearing under the pre-pivot "drop-in replacement" thesis. Under the current memory-first thesis these are **reference-only, out of v1 scope** — a one-way `helios import claude-code` converter (WIRE-COMPAT-01) is the only v0.2.0 touchpoint, and Helios's v1 NDJSON surface emits Helios-native event shapes (see CLI-01, CLI-04). Retain them here as a primary-source map for future reference. §3.5 (`saw_tool_use_block` loop invariant) and §3.6 (reactive compaction, deferred to v0.2.0 ENG-REACT-01) **remain load-bearing for Phase 5 correctness** — do not treat §3.5 as reference-only.

### 3.1 Stream-JSON event set is richer than blueprint §12

**Blueprint `WireEvent` enum (§12, lines 1098–1117)** lists 10 variants: `Init`, `MessageStart`, `MessageDelta`, `ToolUse`, `ToolProgress`, `ToolResult`, `MessageStop`, `Result`, `Hook`, `Error`.

**Reality** (`claude-code/entrypoints/sdk/coreSchemas.ts:1854`, `SDKMessageSchema`): **24+ variants**, including `tool_progress`, `auth_status`, `compact_boundary`, `status`, `hook_started`, `hook_progress`, `hook_response`, `task_started`, `task_progress`, `session_state_changed`, `files_persisted`, `tool_use_summary`, `rate_limit_event`, `elicitation_complete`, `prompt_suggestion`, `user` (with `isReplay` variant), `result.subtype=error_*`.

**Action for STAGE_01:**
- Implement the 10 blueprint variants for initial drop-in compat (this covers core Claude Code consumers — log parsers, simple dashboards).
- Also emit (as `WireEvent::SystemSubtype { subtype: "...", payload: Value }`) pass-through for unknown types so Helios's stream is forward-compatible.
- Add `WireEvent::TaskStarted / TaskProgress / ToolProgress / CompactBoundary` explicitly — Helios wants these (subagent visualization, compaction boundaries for audit, tool streaming). Mark non-core ones `#[serde(default)]`-tolerant so Claude Code JSONL captures with extra fields don't blow up Helios's decoder.

### 3.2 Hook envelope schema

**Verified** (`claude-code/entrypoints/sdk/coreSchemas.ts:387`, `BaseHookInputSchema`):

```json
{
  "session_id": "string",
  "transcript_path": "string",
  "cwd": "string",
  "permission_mode": "string (optional)",
  "agent_id": "string (optional, subagent-only)",
  "agent_type": "string (optional, subagent-only)",
  "hook_event_name": "PreToolUse | PostToolUse | PostToolUseFailure | UserPromptSubmit | SessionStart | Stop | SubagentStart | PreCompact | PermissionRequest",
  // ... event-specific fields:
  "tool_name": "...",          // PreToolUse, PostToolUse
  "tool_input": {},            // PreToolUse, PostToolUse
  "tool_response": {},         // PostToolUse
  "tool_use_id": "...",        // PreToolUse, PostToolUse
  "prompt": "...",             // UserPromptSubmit
  "source": "startup | resume | clear | compact",  // SessionStart
  "stop_hook_active": "bool",  // Stop
  "trigger": "manual | auto",  // PreCompact
  ...
}
```

**Hook command output** (`SyncHookJSONOutputSchema` around the same file):
```json
{
  "continue": "bool (optional)",
  "suppressOutput": "bool (optional)",
  "stopReason": "string (optional)",
  "decision": "approve | block (optional)",
  "systemMessage": "string (optional)",
  "reason": "string (optional)",
  "hookSpecificOutput": {
    "hookEventName": "...",
    "permissionDecision": "allow | deny | ask (PreToolUse only)",
    "updatedInput": {},       // PreToolUse
    "additionalContext": "...",
    "updatedMCPToolOutput": "..."   // PostToolUse
  }
}
```

**Action for STAGE_05:** pin `HookEnvelope` and `HookOutcome` serde shapes exactly to the above. Add `insta` snapshot tests comparing Helios's serialized envelope byte-for-byte to fixtures captured from claude-code. These fixtures are the drop-in compatibility contract.

### 3.3 Hook event set: adds `PostToolUseFailure`, `SubagentStart`, `PermissionRequest`

**Blueprint §8, line 891** lists 12 events. Claude Code ships 9 real PII-audited events; the three **blueprint omits** are `PostToolUseFailure`, `SubagentStart`, `PermissionRequest`. Add to `HookEvent` enum in STAGE_00 so STAGE_05 wiring is forward-compatible. Conversely, drop the blueprint-only-speculative `PreConsolidation`, `PostConsolidation`, `PreBilling`, `TaskGraphNode` from STAGE_00's enum — they're not Claude-Code-compatible, so they belong in a Helios-prefixed enum extension (`HeliosHookEvent`), not the main one.

### 3.4 Settings.json shape

**Verified** (`claude-code/utils/settings/types.ts` + `claude-code/schemas/hooks.ts`): top-level fields are `$schema`, `apiKeyHelper`, `env`, `permissions{allow,deny,ask,defaultMode,additionalDirectories}`, `hooks`, `model`, `mcpServers`, `enabledPlugins`. Hook type discriminator is `"command" | "prompt" | "http" | "agent"` with fields `{command, if?, shell?, timeout, statusMessage?, once?, async?, asyncRewake?}` for `command`.

**Action for STAGE_05:**
- Implement `"command"` type (blueprint scope).
- Forward-pass-through the `prompt`, `http`, `agent` variants — deserialize to an opaque `UnsupportedHandler { kind, raw: Value }` that logs a warning rather than rejecting the file. This makes `helios import claude-code` tolerant of configs that use not-yet-implemented handler types.
- Support `additionalDirectories` in `permissions` — blueprint's policy cascade doesn't mention it. File-path rules in `Write(./src/**/*.rs)` should expand against cwd + additionalDirectories.

### 3.5 Agent loop — `stop_reason === 'tool_use'` is unreliable

**Primary source finding** — `claude-code/query.ts:554-556`:
> `// Note: stop_reason === 'tool_use' is unreliable -- it's not always set correctly. Set during streaming whenever a tool_use block arrives — the sole loop-exit signal. If false after streaming, we're done (modulo stop-hook retry).`

**Impact on blueprint §5.2:** Helios's `match stop_reason { StopReason::ToolUse => dispatch_tools(...) }` is insufficient. The loop must track a boolean `saw_tool_use_block` during stream consumption (flipped true in `consume_stream_with_watchdog` when `StreamEvent::ToolUseStart` arrives) and dispatch tools whenever that flag is set — regardless of the model's emitted stop_reason.

**Action for STAGE_08:** change the loop's state-transition logic from "match stop_reason" to:
```
if saw_tool_use_block:
    -> await_tools + dispatch + resume
elif stop_reason == MaxTokens:
    -> compact
else:
    -> finish
```

Add a regression test `test_unreliable_tool_use_stop_reason` that scripts MockModel to emit a `tool_use_start` block followed by `stop_reason: "end_turn"` (the buggy Anthropic edge case), and asserts the loop still dispatches tools.

### 3.6 Reactive compaction / 413 overflow recovery

Claude Code (`query.ts:280-300`, `hasAttemptedReactiveCompact`, `contextCollapse`, `autoCompactTracking`) has **two** compaction paths: proactive (check token count before API call) and reactive (recover from 413 Payload Too Large on API response). Blueprint §5.2 only has the proactive `StopReason::MaxTokens` path.

**Action for STAGE_08:** ship proactive only (v0). Add `TODO(reactive-compact)` comment in the loop where a 413 from `Model::stream` should trigger a fallback compact. Stage 13 or post-alpha work.

---

## 4. STAGE sequencing corrections

### 4.1 STAGE_04 → use HeliosScratchpad immediately

Baseplan STAGE_04 says `Write` tool creates a `lunaris::Episode::new_scratchpad(...)` manually. Use `HeliosScratchpad::write(path, content)` instead. Also applies to `Read`, `Edit`, `MultiEdit`, `Grep`, `Glob`. The `InMemoryPort` fake (Stage 03) becomes the fallback when `cfg(not(feature = "lunaris"))`. Saves us from reimplementing semantics that Lunaris already got right.

### 4.2 STAGE_03 scope shrinks, STAGE_13 scope shrinks more

With `HeliosScratchpad` pre-built:
- `InMemoryPort` remains Stage 03 scope (fake, no lunaris dep).
- `LunarisPort` delegates to `HeliosScratchpad` + `lunaris.recall()`. What was a Stage-13 stub (`todo!()`) can actually ship working by end of Stage 03 if we spend half a day adding a `lunaris` feature flag. Recommendation: keep the baseplan's Stage 03 → Stage 13 split for sequencing hygiene, but re-scope Stage 13 to **"wire the `lunaris` feature flag and run conformance tests"** rather than "implement the port from scratch."

### 4.3 STAGE_05 — pin JSON shapes before writing handlers

Before implementing `CommandHookEngine`, capture 3–5 hook I/O fixtures from a running claude-code session (or hand-construct them from the schemas cited in §3.2 above). Put them in `crates/helios-hooks/tests/fixtures/`. Use `insta::assert_json_snapshot!` round-trips as the acceptance gate. Rationale: it's easier to match Claude Code's JSON bit-for-bit when you have examples to diff against.

### 4.4 Add STAGE_00.5 — minimal `xtask check-layers`

Baseplan doesn't split out the `cargo xtask check-layers` implementation. Blueprint §3 says this command enforces the layered architecture. **Add as a Stage 00 sub-deliverable**: `xtask/src/main.rs` parses each crate's `Cargo.toml`, asserts its `[dependencies]` set obeys the layer rules. Without this, a careless import of `helios-model` into `helios-core` slips through clippy and silently poisons the architecture. A 200-line xtask prevents that.

---

## 5. Scope-risk flags for keystone phases

Post-pivot, the v0.1.0-alpha roadmap is 9 phases (not 12). Two keystone phases carry concentrated risk and should be revisited at `/gsd-plan-phase` time:

1. **Phase 5 (Agent Engine)** — 4 engineer-days, 8 requirements (ENG-01..08), includes: four-phase explicit loop (Plan → Act → Verify → Reflect), `StreamWatchdog`, parallel tool dispatch, `InProcessSpawner` with depth cap 3, policy + hooks as internal modules, HELIOS.md hierarchy composer. Candidate split at `/gsd-plan-phase 5`: **Phase 5a** (core 4-phase loop + typestate + watchdog + dispatcher) + **Phase 5b** (subagents + policy + hooks + HELIOS.md composer). If scope proves tight, use `/gsd-insert-phase`.

2. **Phase 9 (TUI + Alpha Ship Gate)** — 2.5 engineer-days, bundles 5 TUI requirements + 4 benchmark ship-gate items. TUI + running full benchmark suite + producing scorecard is a lot; SWE-Bench Pro alone can be hours of compute. Candidate split at `/gsd-plan-phase 9`: **Phase 9a** (TUI only, 2d) + **Phase 9b** (ship-gate: benchmark run + scorecard + chaos runs, 0.5d exec + async compute). Decision deferred until we know the actual benchmark wall-clock budget after Phase 7.

## 6. CubeSandbox Day-0 sandbox backend (2026-04-21 user directive)

**Source:** https://github.com/TencentCloud/CubeSandbox

**Verified capabilities** (README + WebFetch 2026-04-21):

| Aspect | Value |
|---|---|
| Isolation model | Hardware-level KVM microVM with dedicated guest kernel per sandbox; eBPF (CubeVS) for inter-sandbox network isolation |
| Cold start | < 60 ms avg, 67 ms p95 under 50-concurrent load, 137 ms p99 (stated by upstream benchmarks) |
| Memory overhead | < 5 MB per sandbox instance |
| Platform | Linux x86_64 with KVM enabled (bare-metal or WSL2) — no macOS/Windows host support |
| API | HTTP REST on `http://127.0.0.1:3000` (configurable), E2B-compatible protocol |
| Language bindings | Python via `e2b_code_interpreter`; **no native Rust SDK** — Helios ships a thin Rust client in `helios-sandbox` over reqwest |
| Snapshot/restore | Not yet — "coming soon" per upstream README 2026-04-21; tracked as v0.2.0 SAND-09 |
| License | Apache 2.0 — compatible with Helios's `Apache-2.0 OR MIT` dual license |
| Production maturity | Stated "production-ready", validated at scale in Tencent Cloud |

**Impact on Helios Phase 6:**

- `CubeSandbox` backend is the Day-0 production choice on Linux x86_64 with KVM; `LocalPtySandbox` (no isolation, WARN log on creation) is the fallback on macOS / non-KVM Linux hosts and dev-test elsewhere.
- `SandboxFactory::detect()` probes `HELIOS_SANDBOX_URL` (default `http://127.0.0.1:3000`) with a 1 s timeout; on success uses `CubeSandbox`, else falls back to `LocalPty`.
- No Firecracker / Docker / E2B / bubblewrap in v1 — CubeSandbox's cold start beats Firecracker by ~40 %, and bubblewrap provides only namespace-level isolation (insufficient for untrusted code execution).
- Helios docs must include an operator install runbook (documented in Phase 6 success criteria).

**Integration-test gating:** all CubeSandbox integration tests are `#[cfg(target_os = "linux")]`-gated + `HELIOS_SANDBOX_INTEGRATION=1`-gated so cross-platform CI stays green without a running daemon.

**Drift note (2026-04-23):** Phase 6 pivoted to **microsandbox** (Rust SDK, upstream beta, pinned 0.3) as the Day-0 backend per user directive. CubeSandbox moved to v0.2.0 roadmap behind the `cube-sandbox-experimental` feature (off by default in v0.1.0-alpha CI). `HostExecSandbox` + `BypassConsent` UX is preserved — the factory no longer silently falls through to any non-microVM path. See `.planning/phases/06-sandbox-cubesandbox-day-0/06-CONTEXT.md` §H (D-30..D-33) for the SDK-drift amendments (`NetworkPolicy` presets only, SDK-native `.timeout`, `secret_env` forward-port, `Drop` chain with `remove_persisted`).

**Phase 6 planning unknown — `templateId`:** the component-tracer deep-dive on the CubeSandbox HTTP API (`.planning/architect/traces/cubesandbox-api-trace.md` §1) surfaced that `POST /sandboxes` requires a `templateId` field, plus optional `timeout`, `envs`, `mounts`, `allowInternetAccess`, `networkConfig`. **Current SAND-01..05 do not cover template lifecycle** (how templates are registered, versioned, selected per eval run). Flag for `/gsd-plan-phase 6` — either add a SAND-08 requirement or document a single pinned `helios-default` template as v1 scope. Also note: snapshot/restore is NYI upstream, so `CubeSandbox::snapshot/restore` must return `SandboxError::SnapshotUnsupported` in v1 and Verify-failed plan steps must recreate the sandbox rather than roll back. The install-and-validate runbook lives at `.planning/architect/CUBESANDBOX_INSTALL.md`.

---

## 7. Tracking

**Applied to repo setup (as of 2026-04-21 pivot):**
- MSRV 1.94 + edition 2024 (`rust-toolchain.toml`, `clippy.toml`, `rustfmt.toml`, `CLAUDE.md`)
- Memory-first pivot baked into `PROJECT.md`, `REQUIREMENTS.md`, `ROADMAP.md`
- Lunaris as first-class `MemoryPort` (no in-memory fake in production) locked into MEM-01..04
- CubeSandbox Day-0 locked into SAND-01..05

**Deferred to phase execution:**
- **Phase 1 (Core)**: `Cargo.toml` workspace deps at latest stable (`cargo add`); `HookEvent` enum with Claude-Code-compatible events (PreToolUse, PostToolUse, PostToolUseFailure, UserPromptSubmit, SessionStart, Stop, SubagentStart, PreCompact, PermissionRequest) plus Helios-native events (PlanStep, VerifyResult, Consolidated, AsOfRead); `xtask check-layers`.
- **Phase 2 (Memory)**: `LunarisPort` wrapping `HeliosScratchpad` + `.fuse_rrf()` + `BgeRerankerV2M3` rerank; consolidate-request via `__lunaris_consolidate__` topic emission.
- **Phase 4 (Tools)**: memory-first `Read` / `Write` / `Edit` / `Grep` via `HeliosScratchpad::write/read/edit/grep`; filesystem fallback for memory-cold paths.
- **Phase 5 (Engine)**: `saw_tool_use_block` loop condition (§3.5), `TODO(reactive-compact)` comment for v0.2.0 ENG-REACT-01.
- **Phase 6 (Sandbox)**: CubeSandbox HTTP client, `SandboxFactory::detect()` with KVM probe.
- **Phase 7 (Eval)**: Scale SEAL standardized harness methodology for SWE-Bench Pro (secondary gate), contamination warnings per OpenAI 2026 SWE-Bench audit, session-scoped recall isolation. τ-Bench / GAIA runners retained from Phase 7 plan, thresholds retired 2026-04-23 — see §8 Terminal-Bench 2.0 for the new primary gate.
- **Phase 8.5 (Eval Backfill + TB-2)**: Wire `Verifier::verify()` → `TaskOutcome::signals` (replace `runner.rs:253` empty-signals mock); perf-gate collectors (loop p50, recall p99, consolidation freshness harness, sandbox cold-start harness); `TerminalBenchTwo` `BenchmarkSuite` impl shelling out to official `tb run` via `tokio::process::Command`; `HELIOS_CHAOS=1` harness; `helios eval all --output md` `AlphaShipGateReport` aggregator. See §8.
- **Phase 9 (TUI + Ship Gate)**: five-pane layout with plan-tree visualization; alpha ship-gate scorecard blocking release until primary (TB-2 ≥ 58 %) + perf + chaos gates pass; SWE-Bench Pro ≥ 45 % secondary (PR-blocks on > 5 % regression).

When a phase is planned via `/gsd-plan-phase`, cross-reference this doc as prior context. This doc is the canonical rollup — if a planning artifact drifts from REFERENCES.md, REFERENCES.md wins.

---

## 8. Terminal-Bench 2.0 — Primary ship-gate harness (added 2026-04-23)

**Status:** authoritative as of 2026-04-23. Primary ship-gate benchmark for v0.1.0-alpha. Supersedes the SWE-Bench Pro ≥ 50 % primary target from 2026-04-21; SWE-Bench Pro now secondary (≥ 45 %, reported, PR-blocks on regression).

### 8.1 What TB-2 is
Terminal-Bench 2.0 (`tbench.ai`, repo `github.com/laude-institute/terminal-bench`, Apache-2.0) is a benchmark for agents operating in real terminal environments. **89 tasks** spanning software engineering, biology, security, gaming. Each task: Docker container with a unique environment, English instruction, human-written oracle solution, automated verification script executed inside the container.

**2.0 shift from 1.x:** turn-based → **time-based limits** per task. Submissions may NOT modify timeouts or resources — the harness is standardized across all leaderboard entries (per official submission rules on tbench.ai). This is the honest-measurement feature that made us flip to TB-2 as primary.

### 8.2 Leaderboard reference points (2026-03)
Source: `tbench.ai/leaderboard/terminal-bench/2.0` (verified 2026-04-23).

| Rank | Agent / Harness | Model | Score |
|------|-----------------|-------|-------|
| 1 | ForgeCode | GPT-5.4 | 81.8 %±2.0 |
| 2 | TongAgents | Gemini 3.1 Pro | 80.2 %±2.6 |
| 3 | ForgeCode | Claude Opus 4.6 | 79.8 %±1.6 |
| — | Claude Code | Claude Opus 4.6 | 58.0 %±2.9 |
| — | (Claude Haiku 4.5 solo) | — | 27.5 % |
| — | (Claude Sonnet 4.5 solo) | — | 46.5 % |

**Helios alpha target: ≥ 58 %.** Rationale: two-tier (Opus planner + Haiku executor) is realistic between Haiku-solo 27.5 % and Opus-solo 79.8 %; matching Claude Code's 58.0 % on the same harness is the compelling alpha headline. Higher is better but not gating.

### 8.3 Integration approach for `helios-eval`
- **Distribution:** Python pip package `terminal-bench`, installable via `uv tool install terminal-bench` or `pip install terminal-bench`. Apache-2.0.
- **CLI entrypoint:** `tb run --agent <custom-agent> --model <spec> --dataset-name terminal-bench-core --dataset-version <pinned>`.
- **Helios wrapper:** `helios-eval` adds a `TerminalBenchTwo` impl of `BenchmarkSuite`. The impl shells out via `tokio::process::Command::new("tb").args(["run", ...])`, parses structured output, and emits per-task + aggregate scores into the Helios `Scorecard`. **Do not embed via PyO3** — TB-2 is not on Helios's hot path, subprocess isolation is simpler and keeps the Python dependency optional.
- **Agent adapter:** TB-2 expects agents to implement its `Agent` interface. Helios ships a thin Python shim (`tools/tb2-agent-helios.py`) that spawns `helios -p <task>` headless and proxies NDJSON events back to the TB-2 harness. Shim lives in-repo, not in the `helios-sdk-py` crate (that's deferred to v0.2.0).
- **Reproducibility:** scorecard metadata records TB-2 harness git SHA, dataset version, Docker image digest per task. `HELIOS_TB2_INTEGRATION=1` gates the live integration test (requires local Docker + `tb` CLI).

### 8.4 What stays, what goes
**Retained from the pre-pivot benchmark set:**
- SWE-Bench Pro runner (Scale SEAL harness) — secondary gate, ≥ 45 %.
- τ-Bench Retail / Airline runners — reported in scorecard, no ship-gate threshold.
- GAIA-1 runner — reported in scorecard, no ship-gate threshold.

**No runner code is deleted.** Phase 7 delivered all four; Phase 8.5 adds TB-2 as a fifth, drops the threshold gating on three.

### 8.5 Scope-risk flags for Phase 8.5
1. **`tb run` output format is not fully documented upstream** — discuss-phase 8.5 must lock on the exact JSON schema or fall back to parsing the markdown report. Component-tracer may need to run `tb run --help` against a live install.
2. **Docker requirement** — TB-2 requires a Docker daemon per task. On macOS dev this means Docker Desktop; on CI this means Linux runner with Docker. Gate the integration test under `HELIOS_TB2_INTEGRATION=1` so default CI stays green.
3. **TB-2 timeouts are per-task** — if a Helios agent hangs, the harness kills it, but Helios's `StreamWatchdog` (45 s) should never be the reason a task times out. Verify the interaction in integration tests.
4. **Submission-rule compliance** — official rules forbid timeout/resource overrides. Our wrapper must surface a hard error if any user config attempts to override `tb run` defaults.
