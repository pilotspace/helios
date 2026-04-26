# Phase 1: Engine Completion - Context

**Gathered:** 2026-04-25
**Status:** Ready for planning
**Mode:** Autonomous (codebase-mapped, web research skipped)

<domain>
## Phase Boundary

Complete the Plan → Act → Verify → Reflect loop integration with real Verifier, add missing integration tests proving the full cycle and verify-fail-triggers-reflect path, and enhance the HELIOS.md hierarchy composer with Lunaris consolidated facts (7th layer) and `paths:` frontmatter glob-conditional rules.

</domain>

<decisions>
## Implementation Decisions

### Loop Integration Tests
- Script MockModel with a multi-turn scenario: Plan (tool_use) → Act (dispatch) → Verify (MockVerifier::always_pass) → Reflect (finish). Assert Session<Finished> reached.
- Script MockModel with verify-failure scenario: MockVerifier::scripted([Fail, Pass]) → first verify fails → reflect → revise_plan → re-plan → re-act → second verify passes → finish. Assert two verify calls happened.
- Script MockModel with verify-timeout: MockVerifier::scripted([Error]) → assert HeliosError::Model bubbles.

### HELIOS.md Lunaris Layer
- Add 7th layer between project ancestor walk and merge: `LunarisPort::recall("helios:facts/<project_id>")` → inject consolidated facts as a synthetic HELIOS.md body
- The compose() method gains an `async fn compose_with_memory<M: MemoryPort>(&self, cwd, user_home, memory, session_id)` variant
- Original sync `compose()` remains for test/dev use without Lunaris
- Facts injected BEFORE the merge step so project-level HELIOS.md still wins on section headers

### HELIOS.md paths: Frontmatter
- Parse YAML frontmatter (between `---` delimiters) in each HELIOS.md file
- If `paths:` field exists, evaluate glob patterns against `cwd` using the `glob` crate
- Skip the file if no pattern matches — this is how per-filetype rules work (e.g., `paths: ["**/*.rs"]`)
- Files without frontmatter are always included (backward compatible)

### Claude's Discretion
- Test count and naming conventions — follow existing patterns in engine tests
- Whether to add `glob` as workspace dep or use simple pattern matching

</decisions>

<code_context>
## Existing Code Insights

### Reusable Assets
- `run.rs:74-265` — Full loop already implemented with typestate transitions, reactive compaction, verify_phase call, Reflect branching (Pass → finish, Pass/Fail → revise_plan, Error → bubble)
- `verify_phase.rs:22-46` — Already works: calls Verifier::verify, projects VerifyReport to MemoryPort, 3 tests passing
- `helios_md.rs:42-69` — HeliosMd::compose() with 3-layer walk (enterprise, user, project ancestors), merge_last_wins, 200KiB cap, 7 tests passing
- `testing.rs` — MockModel, MockVerifier (always_pass, scripted), MockDispatcher, NoopMemory, NullSinkLocal, MockSandbox — full test infrastructure available

### Established Patterns
- `MockModel::from_script(|| vec![...])` for scripted stream events
- `MockVerifier::scripted(vec![VerifyOutcome::...])` for scripted verify outcomes
- `AgentContext::new(...)` 9-arg constructor with Arc wrappers
- `Session::new(SessionId::new(), model_spec(), PathBuf::from("/tmp"))` for test sessions

### Integration Points
- `run.rs:208` calls `verify_phase()` — already wired
- `run.rs:234` `VerifyOutcome::Fail(report)` → `reflecting.revise_plan()` → `planning` → continue — loop already exists
- `helios_md.rs:52-69` compose() — needs async variant for Lunaris integration
- MemoryPort trait in helios-core — `recall()` returns Vec<RetrievedEpisode>

</code_context>

<specifics>
## Specific Ideas

- The full-cycle integration test should use MockModel with TWO scripted turns: first turn produces tool_use + EndTurn, second turn (after reflect) produces EndTurn without tool_use. This proves the loop went through Plan → Act → Verify → Reflect → Plan(revise) → Act → Verify → Finish.
- For the Lunaris layer, use the existing `build_context()` with a filter for `source LIKE 'helios:facts/%'` or a dedicated `recall_facts()` method if one exists on MemoryPort.

</specifics>

<deferred>
## Deferred Ideas

- `paths:` frontmatter with complex glob patterns using the full `globset` crate — if simple pattern matching suffices for v1, defer the full crate dependency
- Async HELIOS.md compose in the hot path (cache result per session, OnceLock pattern from Claude Code research)

</deferred>
