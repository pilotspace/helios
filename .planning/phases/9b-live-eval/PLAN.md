# Phase 9b — Live OpenRouter Eval Wiring

**Status:** In progress  
**Author:** Tin Dang  
**Date:** 2026-04-29

---

## Investigation summary

### Key finding: MockEvalRunner is not injectable

`MockEvalRunner` is a concrete type alias with all 8 generic slots fixed to mock types:

```rust
pub type MockEvalRunner = EvalRunner<
    MockModel, MockDispatcher, NoopPolicy, NoopHookEngine,
    NoopMemory, MockVerifier, NullSinkLocal, MockSandbox,
>;
```

The `M` (model) slot cannot be swapped without a new alias. "Thread the live model into MockEvalRunner" is type-impossible.

### What "mock stack" means for honest measurement

Swapping just the model (`M = Arc<dyn Model>`) while keeping the other 7 mock slots means:

- `MockDispatcher` — model has no real tools
- `NoopMemory` — no recall
- `MockSandbox::noop()` — no real test execution
- **`MockVerifier::always_pass()` — every task passes regardless of model output**

Scorecard `pass_rate` will be artificially high (~1.0). This is **loop-wiring evidence only**, not a real SWE-Bench Pro measurement. SMOKE.md must say this clearly.

### Existing OpenRouter infrastructure

- `OpenRouterModel::from_env(model_id)` — reads `OPENROUTER_API_KEY`, builds the adapter
- `OpenRouterModel::from_env_with(getter, model_id)` — testable variant
- `pricing::free_override` — already consulted by `CostTrackerSink` for `:free` slugs
- `ProviderRegistry::with_defaults` — does NOT yet register `Provider::OpenRouter`

### Call sites of build_eval_context returning MockEvalRunner

Four files take `&MockEvalRunner` by concrete type:
1. `cli/eval.rs::run_suite_named` (line 93)
2. `cli/eval.rs::run_one_suite` (via `run_suite_named`)
3. `cli/replay.rs::run_replay` (line 53-54)
4. `bin/helios-eval-bin.rs::run_suite` + `do_replay`

All must accept `&EvalRunnerHandle` instead.

---

## Minimum diff (3 tasks)

### Task 1 — Provider registry: add OpenRouter factory

File: `crates/helios-provider/src/registry.rs`

Add `with_openrouter(openrouter_key: SecretString)` method (or register inside
`with_defaults` via an `Option<SecretString>` param). Prefer a standalone
`register_openrouter` method to avoid changing `with_defaults` signature
(would break all existing call sites + tests).

Tests (3):
- `openrouter_factory_builds_model_with_valid_key`
- `openrouter_factory_missing_key_returns_shape_error`
- `openrouter_spec_routes_correctly_via_build`

### Task 2 — Gate removal + spec parse + build_eval_context live path

File: `crates/helios-cli/src/runner.rs`

Changes:
- `parse_single_spec`: remove `openrouter:` early-return block (lines 314-318); add
  `"openrouter" => Provider::OpenRouter` arm
- `build_eval_context`: remove the OpenRouter precheck loop (lines 237-248); add
  OpenRouter branch in the `is_mock` else-arm that calls
  `OpenRouterModel::from_env(model_id)?` and constructs `LiveModelMockStackEvalRunner`
- Return type changes from `(MockEvalRunner, Arc<VerifyTrackerSink>)` to
  `(EvalRunnerHandle, Arc<VerifyTrackerSink>)`
- **Leave `build_and_run_prompt` OpenRouter gate (lines 104-114) intact** — Phase 9b is
  eval-only

Tests (3, wiremock'd):
- `parse_openrouter_spec_resolves_provider`
- `build_eval_context_openrouter_missing_key_surfaces_shaped_error`
- `build_eval_context_openrouter_happy_path_with_wiremock`

### Task 3 — EvalRunnerHandle enum + live alias + call-site updates

Files: `crates/helios-eval/src/runner.rs`, `crates/helios-cli/src/runner.rs`,
`crates/helios-cli/src/cli/eval.rs`, `crates/helios-cli/src/cli/replay.rs`,
`crates/helios-cli/src/bin/helios-eval-bin.rs`

Changes:
- `helios-eval/src/runner.rs`: add `LiveModelMockStackEvalRunner` type alias with
  `M = Arc<dyn Model>` and add `with_live_model_mock_stack` constructor
- `helios-cli/src/runner.rs`: add `EvalRunnerHandle` enum with `Mock` and
  `LiveModelMockStack` variants; add dispatch methods `run_suite`, `replay`
- All 4 call sites: change `&MockEvalRunner` → `&EvalRunnerHandle`, call
  `handle.run_suite(suite, &tasks)` / `handle.replay(...)`

Tests (3):
- `eval_runner_handle_mock_variant_dispatches_run_suite`
- `eval_runner_handle_live_mock_stack_dispatches_run_suite`
- `eval_runner_handle_replay_routes_correctly`

---

## Implementation order

1. Task 1 (provider registry) — no downstream deps, self-contained
2. Task 2 (gate removal + spec) — depends on Task 1 for `OpenRouterModel`
3. Task 3 (EvalRunnerHandle + call sites) — depends on Task 2's new return type

Each task: red test → green implementation → `cargo check` → `cargo clippy -- -D warnings` → `cargo fmt` → commit.

---

## Honest measurement constraint (SMOKE.md)

The smoke run using `google/gemma-4-26b-a4b-it:free` (or fallback free slug):
- **Proves**: loop wires end-to-end; model is invoked; tokens consumed; scorecard emitted
- **Does NOT prove**: real benchmark correctness (MockVerifier always passes)
- **Do NOT compare** the resulting `pass_rate` against the ≥50% ship-gate

The ship-gate is gated on real verifier + real sandbox + real tool dispatch — Phase 9c+ work.

---

## Confidence scores

| Dimension | Score | Notes |
|-----------|-------|-------|
| Completeness | 0.95 | All 4 call sites identified, all gate locations mapped |
| Clarity | 0.95 | EvalRunnerHandle enum is the clear seam |
| Practicality | 0.93 | wiremock tests available; smoke model ID needs verification |
| Optimization | 0.92 | Minimal surface change; Anthropic/OpenAI gates preserved |
| Edge Cases | 0.90 | free_override already wired; missing-key path shaped via from_env |
| Self-evaluation | 0.93 | Honest smoke framing documented |

Overall: **0.93** — above 0.90 threshold, proceed to execution.
