# `helios-eval` agent shims

Scripts invoked by external benchmark runners (Terminal-Bench 2.0, …) that
shell out to `helios -p` per task.

## `tb2-agent-helios.py`

TB-2 agent shim (plan 08-5-02 D-13). Spawned by `tb run --agent
crates/helios-eval/tools/tb2-agent-helios.py`.

Requirements:

- Python 3.10+ (stdlib only — no pip installs)
- `helios` binary on `PATH` (built via `cargo build -p helios-cli`)
- File must be executable: `chmod +x
  crates/helios-eval/tools/tb2-agent-helios.py`. CI runs this `chmod` on
  checkout.

Env vars the Rust-side `TerminalBenchTwo::build_tb_command` sets before
spawning:

- `HELIOS_TB2_PLANNER` / `HELIOS_TB2_EXECUTOR` — two-tier model tiers
  forwarded to `helios --planner` / `--executor`.
- `TB2_MAX_TURNS` — overrides the engine turn cap (default 30).

Self-test:

```sh
python3 crates/helios-eval/tools/tb2-agent-helios.py --self-test
```

Pins the D-13 flag set so regressions trip CI rather than a real TB-2
submission.
