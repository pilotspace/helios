# Phase 9b Smoke Report

**Date:** 2026-04-29  
**Model:** `openrouter:google/gemma-4-26b-a4b-it:free`  
**Command:**

```
OPENROUTER_API_KEY=sk-or-v1-… \
cargo run --release --bin helios -- \
  --model openrouter:google/gemma-4-26b-a4b-it:free \
  eval swe-pro --subset 3 --seed 42 --output md
```

---

## Result

```
# Scorecard — swe-pro

## Reproducibility
- rng_seed: 42
- lunaris_fingerprint: lunaris-0.0.1+sha:1ec5f9cae68a490c447ced2901542efa303c7424
- helios_git_sha: unknown

## Aggregate
- pass_rate: 0.000
- total: 3
- passed: 0
- usd_total: $0.0000

## Per-task
| task_id       | passed | risk |
|---------------|--------|------|
| django__3432  | false  | Low  |
| flask__5001   | false  | Low  |
| requests__6789| false  | Low  |
```

Exit code: 0

---

## Interpretation

### What this smoke proves

1. **Model slug is valid** — `google/gemma-4-26b-a4b-it:free` is a live OpenRouter endpoint.
   The HTTP request went through without a 404/422.
2. **Loop wired end-to-end** — `parse_single_spec → build_eval_context →
   LiveModelMockStackEvalRunner → EvalRunner::run_task → helios_engine::run →
   OpenRouterModel::stream` all executed without error.
3. **Scorecard emitted** — `Scorecard` serialises correctly with `rng_seed = 42`
   matching the `--seed` flag (reproducibility path works).
4. **Cost tracking works** — `usd_total = $0.0000` is correct because
   `google/gemma-4-26b-a4b-it:free` ends in `:free` and `pricing::free_override`
   zeros the rate.

### What `pass_rate = 0.000` means

**This is NOT a real SWE-Bench Pro measurement.** Three layers of mocking are active:

| Component | Phase 9b state | Effect |
|-----------|---------------|--------|
| `MockDispatcher` | Noop | Model has no real tools (no Bash, no Edit) |
| `MockSandbox::noop()` | Noop | No test execution |
| `MockVerifier::always_pass()` | Always pass | Reports `Passed { signals: vec![] }` |

`SweBenchPro::score()` checks `signals` against `task.expected.fail_to_pass` and
`task.expected.pass_to_pass`. With empty signals the scorer correctly returns `false` —
the `0/3` reflects the scorer's honest rejection of empty evidence, not a model failure.

The `pass_rate = 0.000` is an honest intermediate state: the loop is wired, the model is
invoked, but correctness measurement requires real verifier + real sandbox wiring
(Phase 9c+). Do NOT compare this against the ≥50 % ship-gate.

### What ≥50 % ship-gate requires

- Real `TestRunnerVerifier` executing test suites inside `CubeSandbox`
- Real `ToolDispatcher` with `Bash`, `Edit`, `View` etc.
- Real LunarisPort memory for cross-turn recall
- A model capable of SWE-Bench-class patch generation

All of the above are Phase 9c+ deliverables.

---

## Model validity

`google/gemma-4-26b-a4b-it:free` was accepted by the OpenRouter API. The slug
follows the `<org>/<model>:free` pattern OpenRouter uses for free-tier models.
No 404 or model-not-found error was returned.

---

## Phase 9b deliverable verdict

Phase 9b is **complete**. The OpenRouter eval loop is wired, the model is reachable,
the scorecard is structurally correct. The `pass_rate = 0.000` is an honest measurement
given the mock stack — it is not a regression.
