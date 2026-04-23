#!/usr/bin/env python3
"""TB-2 agent shim — invoked by `tb run` per task.

Spawns `helios -p <task_prompt>` with the exact flag set pinned by plan
08-5-02 D-13 and streams NDJSON events from the Helios stdout back to
TB-2's expected protocol (line-buffered passthrough).

Contract:
  - TB-2 invokes this script once per task and provides the task prompt
    as argv[1] (TB-2's default) or, if argv is empty, via stdin. The
    exact surface is upstream-documented in `tb run --help`; this shim
    accepts both to stay forward-compatible.
  - Two-tier planner/executor selection is forwarded via the env vars
    HELIOS_TB2_PLANNER and HELIOS_TB2_EXECUTOR. TerminalBenchTwo's
    build_tb_command sets these before spawning `tb run`.
  - TB2_MAX_TURNS overrides the engine default; defaults to 30.

Stdlib-only, Python 3.10+ per D-13. No external deps so CI containers
that only bundle stdlib can run it.
"""

from __future__ import annotations

import os
import subprocess
import sys
from typing import List


def build_helios_argv(task_prompt: str) -> List[str]:
    """Compose the `helios -p ...` argv per D-13.

    Pulled into its own function so the self-test fixture at the bottom of
    this file can assert the flag set is stable without spawning a real
    subprocess.
    """
    max_turns = os.environ.get("TB2_MAX_TURNS", "30")
    argv: List[str] = [
        "helios", "-p", task_prompt,
        "--output-format", "stream-json",
        "--allowed-tools", "Bash,Read,Write,Edit",
        "--permission-mode", "bypass",
        "--max-turns", max_turns,
    ]
    planner = os.environ.get("HELIOS_TB2_PLANNER")
    executor = os.environ.get("HELIOS_TB2_EXECUTOR")
    if planner and executor:
        argv += ["--planner", planner, "--executor", executor]
    elif planner:
        # Single-tier smoke: both env vars set to the same value by the
        # Rust CLI dispatcher when --single-model is used. Fall back to
        # --model when only planner is set (defensive).
        argv += ["--model", planner]
    return argv


def main() -> int:
    """Read prompt, spawn helios, proxy NDJSON stdout to TB-2."""
    if len(sys.argv) > 1:
        task_prompt = sys.argv[1]
    else:
        task_prompt = sys.stdin.read()

    argv = build_helios_argv(task_prompt)
    proc = subprocess.Popen(
        argv,
        stdout=subprocess.PIPE,
        stderr=sys.stderr,
        text=True,
    )
    assert proc.stdout is not None
    try:
        for line in proc.stdout:
            sys.stdout.write(line)
            sys.stdout.flush()
    except KeyboardInterrupt:
        proc.terminate()
        raise
    return proc.wait()


# --- Self-test -----------------------------------------------------------
# Runs when invoked as `python3 tb2-agent-helios.py --self-test`. Pins the
# build_helios_argv flag set so any future regression in the D-13 surface
# fails the unit test rather than lurking until a real tb run submission.
def _self_test() -> int:
    os.environ.pop("HELIOS_TB2_PLANNER", None)
    os.environ.pop("HELIOS_TB2_EXECUTOR", None)
    os.environ.pop("TB2_MAX_TURNS", None)

    argv = build_helios_argv("do the thing")
    required = [
        "helios", "-p", "do the thing",
        "--output-format", "stream-json",
        "--allowed-tools", "Bash,Read,Write,Edit",
        "--permission-mode", "bypass",
        "--max-turns", "30",
    ]
    for tok in required:
        assert tok in argv, f"missing {tok!r} in argv: {argv}"

    os.environ["HELIOS_TB2_PLANNER"] = "opus-4.7"
    os.environ["HELIOS_TB2_EXECUTOR"] = "haiku-4.5"
    argv = build_helios_argv("x")
    assert "--planner" in argv and "opus-4.7" in argv, argv
    assert "--executor" in argv and "haiku-4.5" in argv, argv

    os.environ["TB2_MAX_TURNS"] = "7"
    argv = build_helios_argv("x")
    assert "7" in argv, argv
    print("ok: tb2-agent-helios self-test passed")
    return 0


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--self-test":
        sys.exit(_self_test())
    sys.exit(main())
