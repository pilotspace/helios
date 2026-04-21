# Helios Development Guidelines

**For Claude Code when working in this repository.** These guardrails are load-bearing. Read before writing any code.

---

## Project posture

Helios is a Rust agent harness with the architectural DNA of Claude Code — tool-driven while loop, file-first session state, hook-gated permissions, subagent isolation — generalized into a three-mode product (embedded SDK, self-hosted control plane, managed cloud). Memory is backed by Lunaris (bi-temporal) over Moon (data substrate).

**Canonical references (read these, don't invent alternatives):**
- Master design: `.planning/architect/blueprint.md` — 27 sections. Workspace layout §3, core types §4, agent loop §5, tools §6, subagents §7, hooks §8, policy §9, MCP §10, sandbox §11, wire §12, TUI §13, model §14, memory §15, SDKs §16.
- Build plan: `.planning/architect/baseplan/README.md` — 12 stages, each with scope + acceptance criteria.
- Corrections (baseplan vs. reference reality): `.planning/architect/CORRECTIONS.md` — read after blueprint; it overrides where they conflict.

When a stage prompt and the blueprint conflict, prefer the blueprint. When reality (the sibling `lunaris`/`moon`/`claude-code` repos) conflicts with the blueprint, prefer reality and update CORRECTIONS.md.

## Architecture

- **Rust workspace, 15 crates, layered architecture** (`core → engine → infra → binaries`). Dependency arrows always point inward.
- `helios-core` is **pure** — no I/O, no async runtime, no external deps beyond `serde`, `serde_json`, `thiserror`, `uuid`, `chrono`, `async-trait`, `tokio-util` (for `CancellationToken` in trait signatures only).
- Every trait is `Send + Sync + 'static`. Every async trait uses `#[async_trait]`.
- Prefer generics + static dispatch. `Box<dyn Trait>` / `Arc<dyn Trait>` only where runtime polymorphism is genuinely required (tool registries, hook handlers, model registry).
- The **`Session<S>` typestate** is mandatory — illegal state transitions must be compile errors, not runtime errors. See blueprint §4.2.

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

Helios is a Claude-Code-class agent harness written in Rust. It reproduces Claude Code's proven patterns (tool-driven while loop, file-first session state, hook-gated permissions, subagent isolation, five-layer permission cascade, MCP namespacing) and generalizes them into a three-mode product: embedded SDK, self-hosted control plane, managed cloud. The core is a single `helios` Rust binary (~40 MB, +60 MB with Moon/Lunaris embedded). Python and TypeScript SDKs wrap the Rust core via PyO3 and NAPI-RS. The TUI is `ratatui`. Target audience: teams that want Claude Code's ergonomics without the Node/vendor lock-in, plus enterprises that need auditability, data residency, and model portability.

**Core Value:** **A typestate-driven, drop-in-compatible Claude Code replacement whose architecture makes streaming hangs, double-compaction, orphaned subagents, and transcript corruption compile errors — backed by a durable bi-temporal memory substrate (Lunaris) so compaction promotes facts instead of losing them.**

If everything else fails, this must work: the agent loop (`helios-engine::run`) executes a user prompt against a real model provider, dispatches tool calls with policy/hook gating, streams results back, and reaches `Session<Finished>` without panics, leaks, or drift from Claude Code's wire format.

### Constraints

- **Tech stack**: Rust `1.94` MSRV, edition `2024` — required to align with sibling `lunaris` and `moon` workspaces. Forcing MSRV below 1.94 would fork lunaris types, which kills the memory integration.
- **Tech stack — async runtime**: Tokio. Multi-threaded scheduler, `full` feature. No competing runtimes (async-std, smol) anywhere in the workspace.
- **Tech stack — TUI**: `ratatui` only. No Ink ports, no React-in-terminal.
- **Tech stack — bindings**: PyO3 for Python (`abi3-py39`, single wheel for 3.9–3.13), NAPI-RS v2 for TypeScript (Node 18+).
- **Tech stack — model APIs**: Anthropic is the priority model (prompt caching + thinking blocks native). OpenAI/Gemini/Ollama/vLLM/Bedrock via pluggable `Model` trait — no hardcoded provider list.
- **Compatibility**: Drop-in with Claude Code's `settings.json`, `stream-json` NDJSON wire format, hook envelope JSON, and tool name prompt training. Non-compatible variations require explicit opt-in via new crate (e.g., `helios-policy-opa` alternative to `helios-policy`).
- **Performance — agent loop overhead**: ≤ 20 ms p50 per tool dispatch, excluding the model call. Hard gate.
- **Performance — stream watchdog**: 45 s idle timeout, configurable. Hung streams detected within 45 s with zero false positives on 10 k fault-injected chaos runs.
- **Security — sandbox default**: No `Bash` tool execution runs outside `Sandbox::exec`. No exceptions. `LocalPtySandbox` logs WARN on creation.
- **Security — audit**: Every tool call, hook firing, permission decision, memory write emits an OpenTelemetry span with semconv GenAI attributes. Control-plane audit log is Merkle-chained with WORM retention (v0.2.0).
- **Timeline**: v0.1.0-alpha targets ~17 engineer-days executing the 12-stage baseplan with Claude Code driving + senior Rust engineer reviewing. Practical delivery 3–4 weeks with review and iteration loops.
- **Licensing**: `Apache-2.0 OR MIT` dual license. All contributed code must be under a license compatible with both.
- **Dependency versioning**: Use latest stable `cargo add` resolves to. Exceptions: `lunaris*` (path deps), `pyo3`+`pyo3-async-runtimes` pinned to `maturin` CLI version, `napi*` pinned to `@napi-rs/cli` version, crates with active CVE pinned to patched revision.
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
