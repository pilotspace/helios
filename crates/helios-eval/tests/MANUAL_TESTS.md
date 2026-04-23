# Manual tests — `helios-eval`

These integration tests are gated behind environment variables so they do
not run on dev / CI boxes by default. Each section documents the gate, the
dependencies, the runbook, and the expected output shape.

## HELIOS_SANDBOX_INTEGRATION

Exercises `helios-eval-bin swe-pro --subset 3` end-to-end.

```bash
HELIOS_SANDBOX_INTEGRATION=1 cargo test -p helios-eval \
    --test integration_swe_pro_bin
```

**Expected:** test passes; stdout is a valid `Scorecard` JSON with
`aggregate.total == 3` and `per_task.len() == 3`.

## HELIOS_LUNARIS_INTEGRATION

Exercises `EvalRunner::replay` (EVAL-04) against a real `LunarisPort`.

```bash
HELIOS_LUNARIS_INTEGRATION=1 cargo test -p helios-eval \
    --test integration_replay_lunaris
```

**Expected:** when Lunaris storage is provisioned locally, the test
ingests 5 episodes at monotonic HLCs, calls `replay` at the middle HLC,
and asserts `ReplayReport.episode_count == 3`. Skip-prints when the env
var is absent.

## HELIOS_EVAL_LIVE_DATASET + HF_TOKEN

Smoke-checks the Hugging Face fetch path.

```bash
HELIOS_EVAL_LIVE_DATASET=1 HF_TOKEN=<your-token> cargo test -p helios-eval \
    --test integration_live_hf_fetch
```

**Expected:** `hf_hub::api::sync::Api::new()` succeeds; full fixture
download happens manually during Phase 8 CLI wiring.

---

## Evidence run — SWE-Bench Pro via OpenRouter (`google/gemma-4-26b-a4b-it:free`)

**Gate:** Manual only. CI does NOT execute this section. Requires a
KVM-capable host for CubeSandbox (Phase 8 wiring) and an OpenRouter API
key. Free-tier slug costs `$0.00` via the D-33 sink-side short-circuit;
no real billing exposure.

### Required environment

| Variable | Purpose |
|----------|---------|
| `OPENROUTER_API_KEY` | OpenRouter authentication (set in `~/.zshrc`). |
| `HELIOS_SANDBOX_INTEGRATION=1` | Enable CubeSandbox microVM path. |
| `HELIOS_EVAL_LIVE_RUN=1` | Explicit opt-in for billed + network-dependent runs (free tier here, but the gate applies uniformly). |

### Command (run from repo root)

```bash
cargo run -p helios-eval --bin helios-eval-bin --release -- \
    swe-pro \
    --subset 3 \
    --provider openrouter \
    --model google/gemma-4-26b-a4b-it:free \
    --output    .helios/evidence/swe-pro-google-gemma-4-26b-a4b-it-free-scorecard.json \
    --output-md .helios/evidence/swe-pro-google-gemma-4-26b-a4b-it-free-scorecard.md
```

### Filename sanitization (D-35)

The model slug contains `/`, `:`, and `.` which are awkward in paths. The
convention replaces each of those characters with `-` inside the evidence
filename:

```
google/gemma-4-26b-a4b-it:free   →   google-gemma-4-26b-a4b-it-free
```

### Expected output

- `.helios/evidence/swe-pro-google-gemma-4-26b-a4b-it-free-scorecard.json`
  — full structured scorecard.
- `.helios/evidence/swe-pro-google-gemma-4-26b-a4b-it-free-scorecard.md`
  — human-readable report.
- 3 rows in `per_task[]`.
- `aggregate.cost.usd_total = 0.0` (true zero via the `:free` suffix
  short-circuit in `CostTrackerSink`; D-33).
- Stdout is quiet when both `--output` and `--output-md` are supplied —
  the binary wrote to files instead.

### Commit the artifacts

Per D-36, evidence scorecards are tracked under version control. The
workspace `.gitignore` negates `!.helios/evidence/` so the files above
can be `git add`-ed normally:

```bash
git add .helios/evidence/swe-pro-google-gemma-4-26b-a4b-it-free-scorecard.{json,md}
git commit -m "docs(eval): evidence run — swe-pro via gemma-4-26b-a4b-it:free"
```
