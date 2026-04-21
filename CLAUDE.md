# Helios Development Guidelines

**For Claude Code when working in this repository.** These guardrails are load-bearing. Read before writing any code.

---

## Project posture

**Helios is the first agent harness where long-term memory is the loop, not an afterthought.** Built in Rust on top of Lunaris (bi-temporal memory) and Moon (Redis-compatible MVCC data substrate). The loop is explicit four-phase: Plan → Act → Verify → Reflect. Default configuration ships two-tier model orchestration (expensive planner + cheap executor via `TwoTierModel<P, E>`), KVM-microVM sandbox via TencentCloud CubeSandbox from Day 0, ratatui TUI, and a built-in benchmark harness (`helios eval swe-pro / tau-bench / gaia`). **Not** a Claude Code drop-in — Claude Code is a reference for specific correctness invariants (`saw_tool_use_block`, `:ping` keepalive, typestate session) only. v0.1.0-alpha's ship gate is honest SWE-Bench Pro ≥ 50 % on Scale SEAL's standardized harness.

**Canonical references (read these, don't invent alternatives):**
- **Current thesis and scope:** `.planning/PROJECT.md` — the memory-first pivot (2026-04-21). Read this first.
- **Detailed requirements:** `.planning/REQUIREMENTS.md` — 42 v1 requirements with traceability to 9 phases.
- **Execution plan:** `.planning/ROADMAP.md` — 9 phases, ~17 engineer-days, Plan → Act → Verify → Reflect loop, CubeSandbox Day-0, Lunaris first-class.
- **Primary-source map:** `.planning/architect/REFERENCES.md` — what Lunaris / Moon / CubeSandbox / claude-code actually ship, scope-risk flags for keystone phases. Authoritative. Supersedes blueprint + baseplan where they conflict.
- **Historical snapshots (read for context, not scope):** `.planning/architect/blueprint.md`, `.planning/architect/baseplan/` — the pre-pivot design. Useful for Rust implementation patterns but scope-superseded.

When a historical doc (blueprint / baseplan) conflicts with current docs (PROJECT / REQUIREMENTS / ROADMAP / REFERENCES), current docs win. When reality (sibling repos + CubeSandbox upstream + SEAL leaderboard) conflicts with current docs, update REFERENCES.md + the drifted current doc.

## Architecture

- **Rust workspace, 10 crates + xtask, layered architecture** (`core → engine/memory/provider → tools/sandbox/eval → cli/tui/sdk`). Dependency arrows always point inward.
- **Current crate list:** `helios-core`, `helios-memory`, `helios-provider`, `helios-tools`, `helios-engine`, `helios-sandbox`, `helios-eval`, `helios-cli`, `helios-tui`, `helios-sdk-py`, plus `xtask`. `helios-hooks` and `helios-policy` are internal modules of `helios-engine`, not separate crates. `helios-wire` is folded into `helios-core` (serde event types live with the types). `helios-mcp`, `helios-cp`, `helios-sdk-ts` are deferred to v0.2.0.
- `helios-core` is **pure** — no I/O, no async runtime, no external deps beyond `serde`, `serde_json`, `thiserror`, `uuid`, `chrono`, `async-trait`, `tokio-util` (for `CancellationToken` in trait signatures only).
- Every trait is `Send + Sync + 'static`. Every async trait uses `#[async_trait]`.
- Prefer generics + static dispatch. `Box<dyn Trait>` / `Arc<dyn Trait>` only where runtime polymorphism is genuinely required (tool registries, hook handlers, provider registry, `TwoTierModel` composition).
- The **`Session<S>` typestate** is mandatory — illegal state transitions must be compile errors, not runtime errors. States: `Idle`, `Planning`, `Streaming`, `AwaitingTool`, `Verifying`, `Reflecting`, `Compacting`, `Cancelled`, `Finished`. See REFERENCES.md + Phase 1 success criteria.
- **Memory is first-class**: `LunarisPort` is the default `MemoryPort`. No in-memory fake in the production path; `MockMemoryPort` exists only in `helios-core` unit tests that must not pull Lunaris.
- **Verifier is first-class**: the `Verifier` trait runs after every Act phase; default `TestRunnerVerifier` executes tests in the sandbox and produces a structured `VerifyReport` that feeds Reflect.
- **Two-tier model orchestration**: `TwoTierModel<P: Model, E: Model>` is the default. Planner routes Plan/Reflect phases; Executor routes Act.

## Code standards

- `cargo fmt --check` and `cargo clippy --workspace -- -D warnings` must pass before every commit.
- `#![warn(missing_docs)]` on every public crate root. Every public item has `///` doc comment.
- Every crate has `#[cfg(test)] mod tests` with ≥3 unit tests per module.
- **No `.unwrap()` or `.expect()` in library code.** Use `?` and `.context()`. Tests may use `.expect("reason")`.
- **No `panic!()` in library code** except truly unrecoverable invariants (corrupted state).
- **Every `unsafe` block has a `// SAFETY:` comment** explaining the upheld invariant. Default posture: `#![forbid(unsafe_code)]` unless a crate documents why it needs unsafe.
- **No `.await` while holding locks.** Enforce via clippy `await_holding_lock = "deny"`.

## Toolchain

- **MSRV:** `1.94` — matches sibling `lunaris` and `moon` workspaces. (Original blueprint said 1.83; bumped to 1.94 so we can embed lunaris without fork. See CORRECTIONS.md §MSRV.)
- **Edition:** `2024`.
- **Release profile:** `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.

## Dependency versions

- **Use the latest stable version** of every library. The version pins in `blueprint.md` §3 are illustrative snapshots from blueprint authoring time — do **not** copy them verbatim. At STAGE_00 run `cargo add <crate>` (which resolves to latest) or `cargo search <crate>` and pick the newest `0.x` / `1.x` that compiles under MSRV 1.94.
- When a breaking release lands upstream, bump. Don't pin to an old minor to avoid migration work — pay the migration cost once, not every PR.
- **Exceptions** (require explicit justification in PR):
  - `lunaris = { path = "../lunaris/crates/lunaris" }` — local path dep, version is whatever that workspace exposes.
  - `pyo3` / `pyo3-async-runtimes` / `napi` — bindings; match the paired `maturin` / `napi-rs` CLI version in `pyproject.toml` / `package.json`.
  - Any crate with a CVE or known soundness issue pinned to the patched version.
- After every `Cargo.lock` change: `cargo audit` must pass. Add to pre-commit if you find yourself forgetting.

## Naming

- Crate names: `helios-<layer>`, kebab-case. E.g. `helios-core`, `helios-engine`, `helios-sdk-py`.
- Module names: `snake_case`.
- Type / trait names: `PascalCase`.
- Functions / methods: `snake_case`.
- Constants: `SCREAMING_SNAKE_CASE`.
- ID newtypes via the `id_type!` macro in `helios-core/src/id.rs` (once it exists after STAGE_00).
- Lifetimes: `'a`, `'conn`, `'static` — lowercase, descriptive when non-trivial.

## Testing discipline

- **Unit tests** per crate inline in `#[cfg(test)] mod tests`.
- **Integration tests** in `tests/` for cross-crate behavior.
- **Property tests** (`proptest`) for codec (`helios-wire`) and policy (`helios-policy`).
- **Snapshot tests** (`insta`) for wire event fixtures, settings.json parsing, CLI output.
- **Criterion benchmarks** in `benches/` for any hot-path code (`helios-engine` agent loop, `helios-wire` codec, `helios-policy` cascade).
- **`trybuild` compile-fail tests** in `tests/compile_fail/` for typestate guarantees.
- Tests that require network: **use `wiremock`**. No live API calls in `cargo test`.

## PR discipline

- **One crate per PR during initial build.** Stages are atomic — don't ship half of `helios-engine`.
- PR must pass `cargo test --all-features -p <crate>` and `cargo clippy -p <crate> -- -D warnings` before merge.
- Acceptance criteria come from the stage prompt. If you add or relax a criterion, explain why in the PR description.
- `cargo xtask check-layers` enforces the layered-architecture rules (blueprint §3). Run before pushing.

## Git commit format

```
<type>(<scope>): <short summary>

<body — detailed description, motivation, context>

<footer — references to issues, breaking changes>
author: Tin Dang
```

Types: `feat`, `fix`, `refactor`, `docs`, `test`, `chore`, `perf`, `ci`, `build`, `style`, `revert`.
Scope: `core`, `engine`, `tools`, `hooks`, `policy`, `mcp`, `sandbox`, `wire`, `tui`, `model`, `memory`, `sdk-py`, `sdk-ts`, `cli`, `cp`.

## Hard rules

- **MUST use `mcp__serena`** for code search/browse/symbols when working inside the Helios repo after STAGE_00. Before STAGE_00 (empty repo), use Grep/Glob.
- **MUST design for failure** in every IO path: timeouts, cancellation propagation, retries with backoff, circuit breakers where appropriate. The `StreamWatchdog` in `helios-engine` is the canonical example — reproduce that pattern.
- **MUST validate new features** via red/green TDD. Write the failing test first.
- **NEVER `--no-verify`** on git commits or pushes unless the user explicitly authorized it.
- **NEVER `Box<dyn Trait>`** where generics suffice. Static dispatch first; dynamic only at the configuration boundary.

## Reference codebases

These are sibling checkouts, **read-only from Helios's perspective**:

- `/Users/tindang/workspaces/tind-repo/moon` — Redis-compatible data substrate. Helios consumes transitively via `lunaris-storage-moon`. Moon is a single binary+library crate (not a workspace).
- `/Users/tindang/workspaces/tind-repo/lunaris` — bi-temporal memory layer. Helios's `MemoryPort` adapter wraps `lunaris::Lunaris` and `lunaris::recipes::HeliosScratchpad`. Facade crate is at `lunaris/crates/lunaris/` (not `lunaris-core`).
- `/Users/tindang/workspaces/tind-repo/claude-code` — reference TypeScript harness. Helios's wire protocol, hook envelope, and settings.json shape match it for drop-in compatibility. Authoritative schemas: `entrypoints/sdk/coreSchemas.ts`, `schemas/hooks.ts`, `utils/settings/types.ts`.

**Do not import from these repos directly.** Consume lunaris via `Cargo.toml` path dep. Port claude-code concepts by reading its TS and reimplementing in Rust.

<!-- GSD:project-start source:PROJECT.md -->
## Project

**Helios**

Helios is the first agent harness where long-term memory is the loop, not an afterthought. Built in Rust on top of Lunaris (bi-temporal memory) and Moon (Redis-compatible MVCC data substrate), Helios runs a four-phase Plan → Act → Verify → Reflect loop where every thought, tool call, test result, and decision is a durable, time-stamped, cross-session-recallable Episode. Default configuration ships with two-tier model orchestration (expensive planner + cheap executor via `TwoTierModel<P, E>`), a KVM microVM sandbox via TencentCloud CubeSandbox from Day 0, a ratatui TUI, and a built-in benchmark harness for SWE-Bench Pro, τ-Bench, and GAIA. Target audience: teams that want a coding agent that *actually remembers* across sessions, can replay past reasoning at any HLC timestamp, and outperforms Claude Code / Aider / Cline on the Scale SEAL standardized leaderboard. **Not** a drop-in Claude Code clone — Claude Code is a reference for specific correctness invariants only.

**Core Value:** **A memory-first Rust agent harness that treats retrieval, verification, and consolidation as loop primitives — not tools the agent has to learn to call — backed by production-grade bi-temporal storage (Lunaris + Moon), KVM microVM isolation (CubeSandbox), and shipped with a built-in benchmark runner whose targets are honest measurements on Scale SEAL's standardized SWE-Bench Pro / τ-Bench / GAIA harness.**

If everything else fails, this must work: `helios eval swe-pro --model two-tier` runs 100 SWE-Bench Pro tasks start-to-finish through the Plan → Act → Verify → Reflect loop, with every episode persisted to Lunaris, every verify gate enforced inside a CubeSandbox microVM, and a final SEAL-standardized score ≥ 50 % (honest ship gate, beats Claude Opus 4.5 @ 45.9 % on the same methodology).

### Constraints

- **Tech stack**: Rust `1.94` MSRV, edition `2024` — required to embed Lunaris and link Moon's types without forking.
- **Tech stack — async runtime**: Tokio. Multi-threaded scheduler, `full` feature. No competing runtimes.
- **Tech stack — TUI**: `ratatui` only.
- **Tech stack — bindings**: PyO3 for Python (`abi3-py39`, single wheel for 3.9–3.13). NAPI-RS TypeScript SDK deferred to v0.2.0.
- **Tech stack — sandbox**: CubeSandbox (HTTP client, Linux x86_64 + KVM required) is the Day-0 backend. `LocalPtySandbox` fallback for macOS / non-KVM Linux (dev/test only, WARN log). No Firecracker / Docker / E2B / bubblewrap in v1.
- **Tech stack — model APIs**: Anthropic and OpenAI in v1. Others via pluggable `Model` trait — no hardcoded provider list. **Two-tier orchestration is default**: `TwoTierModel<Planner, Executor>` (default: Opus 4.7 + Haiku 4.5).
- **Memory**: Lunaris is first-class. `LunarisPort` is the default `MemoryPort`. `MockMemoryPort` exists only for `helios-core` unit tests.
- **Loop**: Plan → Act → Verify → Reflect is opinionated. `Verifier` is mandatory (`--skip-verify` escape hatch for ad-hoc `helios -p`; always-on in `helios eval`).
- **Compatibility**: **Not** drop-in with Claude Code in v0.1.0-alpha — that's a v0.2.0 one-way importer goal only. Claude Code is referenced for correctness invariants (`saw_tool_use_block`, `:ping` keepalive, typestate session) only.
- **Performance — agent-loop overhead**: ≤ 15 ms p50 per tool dispatch, excluding model call and sandbox cold-start. Hard gate.
- **Performance — hybrid RRF recall**: p99 ≤ 200 ms for session-scoped query over 10 k-episode corpus. Hard gate.
- **Performance — sandbox cold start**: ≤ 100 ms p95 end-to-end (CubeSandbox's own benchmark is 67 ms p95; allowance for HTTP overhead).
- **Performance — stream watchdog**: 45 s idle timeout, configurable. Hung streams detected within 45 s with zero false positives on 10 k fault-injected chaos runs.
- **Performance — consolidation freshness**: ≤ 60 s from Episode ingest to consolidated fact available in recall.
- **Security — sandbox default**: No `Bash` tool execution runs outside `Sandbox::exec`. No exceptions. `LocalPtySandbox` logs WARN on creation.
- **Security — audit**: Every tool call, hook firing, permission decision, memory write emits an OpenTelemetry span with semconv GenAI attributes. Control-plane audit log is Merkle-chained WORM (v0.2.0).
- **Benchmark honesty**: all published scores use Scale SEAL's standardized harness unless explicitly marked (e.g., "Anthropic-reported"). Per-instance contamination warnings per OpenAI 2026 SWE-Bench Verified audit.
- **Timeline**: v0.1.0-alpha targets ~17 engineer-days executing the 9-phase roadmap. Practical delivery 3–4 weeks with review cycles.
- **Licensing**: `Apache-2.0 OR MIT` dual license. CubeSandbox dep is Apache 2.0, compatible.
- **Dependency versioning**: Use latest stable `cargo add` resolves to. Exceptions: `lunaris*` (path deps), `pyo3`+`pyo3-async-runtimes` pinned to `maturin` CLI version, crates with active CVE pinned to patched revision.
<!-- GSD:project-end -->

<!-- GSD:stack-start source:STACK.md -->
## Technology Stack

Technology stack not yet documented. Will populate after codebase mapping or first phase.
<!-- GSD:stack-end -->

<!-- GSD:conventions-start source:CONVENTIONS.md -->
## Conventions

Conventions not yet established. Will populate as patterns emerge during development.
<!-- GSD:conventions-end -->

<!-- GSD:architecture-start source:ARCHITECTURE.md -->
## Architecture

Architecture not yet mapped. Follow existing patterns found in the codebase.
<!-- GSD:architecture-end -->

<!-- GSD:skills-start source:skills/ -->
## Project Skills

No project skills found. Add skills to any of: `.claude/skills/`, `.agents/skills/`, `.cursor/skills/`, or `.github/skills/` with a `SKILL.md` index file.
<!-- GSD:skills-end -->

<!-- GSD:workflow-start source:GSD defaults -->
## GSD Workflow Enforcement

Before using Edit, Write, or other file-changing tools, start work through a GSD command so planning artifacts and execution context stay in sync.

Use these entry points:
- `/gsd-quick` for small fixes, doc updates, and ad-hoc tasks
- `/gsd-debug` for investigation and bug fixing
- `/gsd-execute-phase` for planned phase work

Do not make direct repo edits outside a GSD workflow unless the user explicitly asks to bypass it.
<!-- GSD:workflow-end -->

<!-- GSD:profile-start -->
## Developer Profile

> Profile not yet configured. Run `/gsd-profile-user` to generate your developer profile.
> This section is managed by `generate-claude-profile` -- do not edit manually.
<!-- GSD:profile-end -->
