# Milestones

## v0.1.0-alpha — Memory-First Engine (archived 2026-04-25)

**Goal:** Ship a memory-first Rust agent harness with Plan → Act → Verify → Reflect loop, Lunaris/Moon memory, CubeSandbox isolation, two-tier model orchestration, and honest benchmark harness (Terminal-Bench 2.0 primary, SWE-Bench Pro secondary).

**Status:** 96% complete (8/10 phases done, 49/51 plans executed). Phase 9 TUI near-complete (51 tests passing, 3 gap-closure plans done). Archived to begin v1.0 Studio milestone.

**Shipped crates:** helios-core, helios-memory, helios-provider, helios-tools, helios-engine, helios-sandbox, helios-eval, helios-cli, helios-tui, helios-mcp, xtask

**Key decisions:**
- Memory-first pivot (2026-04-21): Lunaris + Moon as differentiators, not Claude Code clone
- Four-phase explicit loop: Plan → Act → Verify → Reflect
- Two-tier model orchestration default: TwoTierModel<Planner, Executor>
- CubeSandbox Day-0 sandbox backend (microsandbox Rust SDK shipped)
- Terminal-Bench 2.0 as primary benchmark gate (2026-04-23 pivot from SWE-Bench Pro)
- MCP shipped in W2 (stdio client + ToolRegistry integration + CLI management)

**Phases (9 + 1 inserted):**
1. ✅ Core Types & Typestate
2. ✅ Memory via Lunaris
3. ✅ Providers & Two-Tier
4. ✅ Memory-First Tools & Verifier
5. ✅ Agent Engine (keystone)
6. ✅ Sandbox (Microsandbox Day-0)
7. ✅ Eval Harness
8. ✅ CLI
8.5. ✅ Eval Backfill & Terminal-Bench 2.0
9. ⏸ TUI & Alpha Ship Gate (96% — archived for Studio milestone)

**Remaining from v0.1.0-alpha (carried forward):**
- Phase 9: Final UAT verification pass (51 tests green, needs full re-UAT)
- ENG-02: Full Plan → Act → Verify → Reflect integration with real Verifier
- ENG-05: VerifyPhase runs after every Act phase
- ENG-08: HELIOS.md hierarchy composer
