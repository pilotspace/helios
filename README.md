# Helios

**A Rust agent harness with the architectural DNA of Claude Code — generalized.**

Helios is a Claude-Code-class agent harness written in Rust. It inherits Claude Code's proven patterns (tool-driven while loop, file-first session state, hook-gated permissions, subagent isolation, five-layer permission cascade) and adds what Claude Code doesn't have: a durable bi-temporal memory substrate (Lunaris + Moon), typed subagent handoff, a sandbox abstraction, a control plane, and model portability across Anthropic / OpenAI / Gemini / Ollama / vLLM / Bedrock.

The core is a single `helios` Rust binary (~40 MB, +60 MB with Moon/Lunaris embedded). Python and TypeScript SDKs wrap the Rust core via PyO3 and NAPI-RS. The TUI is `ratatui`. The wire protocol is NDJSON identical in shape to Claude Code's `stream-json`. Model providers are pluggable; Claude is the priority model.

> **Status: pre-alpha, foundation phase.** The blueprint is complete (see `.planning/architect/blueprint.md`, 27 sections). The 12-stage build plan is frozen (see `.planning/architect/baseplan/README.md`). Code lands stage-by-stage via GSD-managed phases — STAGE_00 (workspace + `helios-core` types) is the first executable phase.

---

## Why Helios

Every existing agent harness fails one of three tests:

- **Claude Code** passes ergonomics but fails openness — proprietary, Node-based, Anthropic-locked.
- **LangGraph / CrewAI / AutoGen** pass openness but fail the harness test — they're frameworks, not harnesses. No TUI, no sandbox, no permission cascade, no MCP server, no control plane.
- **OpenHands / Devin** pass the harness test but fail generality — they encode specific workflows (autonomous SWE, code-gen).

Helios's bet: pass all three by copying Claude Code's loop verbatim, building on a proper data substrate (Moon + Lunaris), using Rust for a small crash-safe embeddable core, and shipping open-core so enterprises can adopt without a B2B contract.

See `.planning/architect/blueprint.md` §2 for the long-form argument.

## Architecture at a glance

```
helios/
├── crates/
│   ├── helios-core/        # Domain: pure types + traits, no I/O, no runtime
│   ├── helios-engine/      # Application: typestate-driven agent loop, dispatch, subagents
│   ├── helios-tools/       # Infra: Read/Write/Bash/Grep + 10 more built-in tools
│   ├── helios-hooks/       # Infra: Command/HTTP/Wasm hook handlers
│   ├── helios-policy/      # Infra: five-layer permission cascade
│   ├── helios-mcp/         # Infra: MCP client + server
│   ├── helios-sandbox/     # Infra: bubblewrap / docker / firecracker / E2B
│   ├── helios-wire/        # Infra: NDJSON stream-json codec
│   ├── helios-tui/         # Infra: ratatui interactive mode
│   ├── helios-model/       # Infra: Anthropic / OpenAI / Gemini / Ollama / vLLM
│   ├── helios-memory/      # Infra: LunarisMemoryPort adapter
│   ├── helios-cli/         # Binary: the `helios` command
│   ├── helios-cp/          # Binary: control plane (tenant / billing / audit / policy)
│   ├── helios-sdk-py/      # Binding: PyO3 Python SDK
│   └── helios-sdk-ts/      # Binding: NAPI-RS TypeScript SDK
├── benches/                # Criterion benchmarks (cross-crate)
├── xtask/                  # Build automation (cargo xtask check-layers, etc.)
└── docs/adr/               # Architecture Decision Records
```

**Layered architecture rules** — `cargo xtask check-layers` enforces these:

| Crate | May import | Role |
|---|---|---|
| `helios-core` | std, `serde`, `thiserror`, `uuid`, `chrono`, `async-trait`, `tokio-util` | Domain types, errors, trait contracts |
| `helios-engine` | `helios-core` | Agent loop, orchestration |
| `helios-tools/hooks/policy/mcp/sandbox/wire/tui/model/memory` | `helios-core` | Trait implementations |
| `helios-cli`, `helios-cp`, `helios-sdk-py`, `helios-sdk-ts` | everything above | Wiring only — no business logic |

## The type system is the architecture

Three examples of Rust's type system carrying architectural weight:

**Typestate prevents bad transitions.** `Session<Idle>` → `Session<Streaming>` → `Session<Finished>`. Calling `session.begin_stream()` on a `Session<Finished>` is a compile error, not a runtime assertion.

**Generic traits compose zero-cost.** `run::<Anthropic, DispatcherImpl, FiveLayerCascade, LunarisMemoryPort, TuiSink, BubblewrapSandbox>(...)` — monomorphized, no vtable, every method a direct jump. Substitute `Ollama` for `Anthropic` with zero runtime overhead.

**`Send + Sync + 'static` audits concurrency.** Every trait has these bounds. `Rc` or thread-unsafe state in a tool impl is a compile error, not a chaos test.

## Build roadmap (12 stages)

| Stage | Scope | Time |
|---|---|---|
| 00 | Workspace + `helios-core` types | 1 d |
| 01 | `helios-wire` NDJSON codec | 0.5 d |
| 02 | `helios-model` + Anthropic adapter | 2 d |
| 03 | `helios-memory` with fake in-memory Lunaris | 1 d |
| 04 | `helios-tools` built-ins (Read/Write/Bash/Grep) | 2 d |
| 05 | `helios-hooks` Command handler | 1 d |
| 06 | `helios-policy` five-layer cascade | 1 d |
| 07 | `helios-sandbox` bubblewrap + local-pty | 1.5 d |
| 08 | `helios-engine` agent loop (the big one) | 3 d |
| 09 | `helios-cli` headless mode | 1 d |
| 10 | `helios-tui` ratatui renderer | 2 d |
| 11 | `helios-sdk-py` Python SDK | 1.5 d |

**Total: ~17 engineer-days**, ~3–4 weeks with review and iteration.

Full per-stage prompts: [`.planning/architect/baseplan/`](.planning/architect/baseplan/).

**Deferred post-alpha:** MCP client/server (Stage 12), real Lunaris integration (Stage 13), TypeScript SDK (Stage 14), control plane workstream, Firecracker/E2B sandboxes, Wasm hooks.

## Getting started

**Prerequisites:**
- Rust `1.94` (`rust-toolchain.toml` pins this automatically)
- For Linux sandbox: `bubblewrap` (`apt install bubblewrap`)
- For memory layer: sibling `lunaris` and `moon` checkouts at `../lunaris` and `../moon`

**Build:**
```bash
cargo build --workspace
cargo test --workspace --all-features
cargo clippy --workspace -- -D warnings
cargo xtask check-layers
```

**First run (post-alpha):**
```bash
helios -p "summarize docs and find TODOs" --model claude-sonnet-4-5
```

During the build phase, the correct command is `cargo check -p helios-core` at STAGE_00 and forward — the `helios` binary doesn't exist until STAGE_09.

## Reference codebases

Helios is informed by three sibling checkouts (read-only):

- **[moon](../moon)** — Redis-compatible data substrate. Single binary+library crate. Helios consumes transitively via `lunaris-storage-moon` over the wire protocol (not as a direct Rust dep).
- **[lunaris](../lunaris)** — bi-temporal memory layer built on Moon. Helios's `MemoryPort` adapter wraps `lunaris::Lunaris` and `lunaris::recipes::HeliosScratchpad` (a pre-built Helios integration recipe).
- **[claude-code](../claude-code)** — the reference TypeScript harness. Helios's wire protocol, hook envelope, and settings.json shape are drop-in compatible. Authoritative schemas live at `claude-code/entrypoints/sdk/coreSchemas.ts`, `claude-code/schemas/hooks.ts`, `claude-code/utils/settings/types.ts`.

## Benchmarks we commit to

PR-blocking on regression > 5% (runs in CI, see Stage 12+):

| Suite | Target |
|---|---|
| SWE-Bench-Verified | ≥ 50 % pass rate with Claude Sonnet 4.5 |
| SWE-Bench-Lite | ≥ 55 % |
| τ-Bench Retail | ≥ 80 % |
| GAIA Level-1 | ≥ 60 % |
| Agent-loop overhead | ≤ 20 ms p50 (excluding model call) |
| Stream watchdog | 100 % — hung streams detected within 45 s, zero false positives |
| Subagent isolation | 100 % — parent OOM-free when child OOMs (10 k runs) |
| Settings.json compat | ≥ 95 % — import 100 real Claude Code settings, verify identical agent behavior |

## Repository conventions

- Read [`CLAUDE.md`](CLAUDE.md) before writing any code. It's the behavioral contract for contributors (and AI assistants) working in this repo.
- Before STAGE_00, the repo has no `crates/`, no `Cargo.toml`, no `src/`. That's intentional — don't invent a skeleton ahead of the plan.
- Planning artifacts live under `.planning/`. Build via `/gsd-plan-phase`, execute via `/gsd-execute-phase`. Current state: roadmap to be generated by `/gsd-new-project` from the baseplan.
- Commit format: `<type>(<scope>): <summary>` with body and `author: Tin Dang` footer. See [`CLAUDE.md`](CLAUDE.md#git-commit-format) for the full template.

## License

`Apache-2.0 OR MIT` (dual license, contributor's choice).

## Documentation

- **Blueprint** — `.planning/architect/blueprint.md` (canonical design, 27 sections)
- **Build plan** — `.planning/architect/baseplan/README.md` (12 staged prompts)
- **Corrections** — `.planning/architect/CORRECTIONS.md` (baseplan vs. reference-codebase reality; overrides baseplan when they conflict)
- **ADRs** — `docs/adr/` (created at STAGE_00)
- **Contributor guide** — [`CLAUDE.md`](CLAUDE.md)
