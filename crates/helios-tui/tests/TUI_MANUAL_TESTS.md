# Helios TUI — Manual Test Checklist

Scope: behaviour that `ratatui::backend::TestBackend` cannot verify —
real terminal init/restore, live resize, bracketed paste from a real
clipboard, panic unwinding, and tmux-over-SSH path. See
`09-UI-SPEC.md §12` for the authoritative row list; this file is the
operational runbook.

Run once per release candidate against **three terminals**:

- **xterm** (Linux x86_64, local)
- **iTerm2** (macOS)
- **tmux-over-SSH** (any Linux host reached via `ssh host -t tmux new`)

Tick each cell. A row must pass in all three columns to ship.

---

## Setup

1. Build release binary: `cargo build --release -p helios-cli`.
2. Export `HELIOS_API_KEY=…` or set a `MockModel` via `helios -p '' --model mock` (the helios-cli smoke path).
3. In each terminal, `cd` into the workspace root and run `./target/release/helios` — no arguments drops into the TUI.

Signature visual check before any row: the **Helios Phase Wheel** (D-39) — on entering the TUI you should see the `◌ ◯ ◎ ◉ ⊙ ◉ ◎ ◯` iris-opening sequence in amber as the signature spinner. That IS the logo; generic braille means something is wrong.

---

## Row matrix (UI-SPEC §12)

| Test | xterm | iTerm2 | tmux-ssh |
|------|:-----:|:------:|:--------:|
| Bracketed paste: 5-line clipboard block inserts verbatim (no premature submit) | ☐ | ☐ | ☐ |
| Ctrl+C × 2 within 500 ms quits cleanly; terminal prompt not garbled | ☐ | ☐ | ☐ |
| Ctrl+C × 1 then wait 1 s then Ctrl+C × 1 does NOT quit (latch resets) | ☐ | ☐ | ☐ |
| Resize mid-stream (drag terminal corner) — layout re-flows, no panic | ☐ | ☐ | ☐ |
| Panic injection (`HELIOS_PANIC_INJECT=1` env or `/crash` debug command) — terminal restored before backtrace; `reset` unnecessary | ☐ | ☐ | ☐ |
| Approval modal focus: typing letters during modal does NOT leak into input pane | ☐ | ☐ | ☐ |
| Slash palette: press `/`, type `cl`, Enter → `/clear` runs; transcript empties | ☐ | ☐ | ☐ |
| Stub toast: press `Ctrl+R` → 2 s blue `[ Ctrl+R search ] deferred to v0.2.0` toast replaces status row | ☐ | ☐ | ☐ |
| `NO_COLOR=1 helios` — no ANSI color codes in output; glyphs (✓ ✗ ⏳ ⊘ ⊙) intact | ☐ | ☐ | ☐ |
| Helios Phase Wheel (D-39): entering TUI shows the amber iris `◌ ◯ ◎ ◉ ⊙` sequence, NOT a braille spinner | ☐ | ☐ | ☐ |
| Phase Wheel — Act kind: during a tool dispatch the card glyph uses the quadrant-block sequence `▖ ▘ ▝ ▗` in cyan | ☐ | ☐ | ☐ |
| Windows Terminal (optional — if Windows hardware available): Shift+Tab OR Alt+m cycles permission mode (D-38) | ☐ n/a | ☐ n/a | ☐ n/a |

Row count: **12 rows × 3 terminals = 36 cells.** Acceptance gate per 09-05 PLAN.md Task 2: `rg -c '☐' TUI_MANUAL_TESTS.md ≥ 30`.

---

## Detailed protocols

### Bracketed paste (5-line block)

1. Copy the following to clipboard:
   ```
   line-1
   line-2
   line-3
   line-4
   line-5
   ```
2. With Helios open and the input pane focused, paste (`Cmd+V` / `Ctrl+Shift+V`).
3. **Pass:** all 5 lines appear verbatim in the input pane; the input pane grows from 3 → 5 rows; **no** submission is triggered by the embedded newlines (D-28).
4. **Fail:** any of the lines is submitted as a separate prompt, or only the first line appears.

### Ctrl+C double-tap quit (≤500 ms)

1. In an idle TUI session, press Ctrl+C then Ctrl+C again within ~half a second.
2. **Pass:** TUI exits; your shell prompt renders correctly (no stray ANSI escapes, cursor visible, mouse capture off).
3. **Fail:** only one `^C` echoes and session continues, OR shell prompt garbled / cursor hidden after exit (implies TerminalGuard did not drop).

### Ctrl+C latch reset (>500 ms)

1. Press Ctrl+C once. Wait a full second. Press Ctrl+C once.
2. **Pass:** session stays alive. The first `Ctrl+C` armed the quit latch (a toast "Press Ctrl+C again to quit" may briefly appear); after 500 ms the latch resets, so the second tap is independently a "first tap" again, not a quit.
3. **Fail:** session exits.

### Resize mid-stream

1. Start a long-running prompt (e.g., `helios -p 'write a 200-line poem'`).
2. While the assistant is streaming, drag the terminal's bottom-right corner to resize by ≥10 rows/cols.
3. **Pass:** Layout re-splits on the next frame (within ~33 ms tick). Panes redraw cleanly — no torn rows, no duplicated status bar, no panic. Streaming resumes in the new width.
4. **Fail:** rendering artifacts, panic backtrace, hang.

### Panic unwinding (TerminalGuard drop + panic hook)

1. Set `HELIOS_PANIC_INJECT=1` in the environment (or use the debug `/crash` slash command if enabled in the build).
2. Start Helios and trigger the injected panic.
3. **Pass:**
   - Terminal cursor returns to the shell BEFORE the `RUST_BACKTRACE` trace is printed.
   - `tput cnorm` (cursor visible) holds — no need to run `reset`.
   - Alternate screen is exited (your scrollback shows the pre-Helios content).
4. **Fail:** shell prompt below the backtrace is invisible / mid-screen / on alternate buffer. If you need `reset`, the triple (init_terminal + TerminalGuard + install_panic_hook) did NOT hold — file a bug against `helios-tui::terminal`.

### Approval modal focus trap

1. Trigger a tool call that requires approval (Phase 9 wiring: run `helios` with a policy requiring Ask — easiest is setting `HELIOS_POLICY=ask_always` or similar per CLI flags when they land).
2. While the magenta double-bordered modal is up, press `abcdef` on the keyboard.
3. **Pass:** the letters do NOT appear in the input pane. Only `y` / `Y` / `n` / `N` / `Esc` affect modal state; everything else is silently swallowed.
4. **Fail:** letters leak through into the input pane textarea.

### Slash palette roundtrip

1. In the idle TUI, press `/`. The cyan-bordered palette modal opens showing 5 commands (/clear /help /model /plan /replay).
2. Type `cl` — the palette should filter to `/clear` only.
3. Press Enter.
4. **Pass:** the `/clear` command runs; the transcript pane empties; palette closes; focus returns to input.
5. **Fail:** palette does not filter, Enter does not execute, or `/clear` does nothing.

### Stub-toast for Ctrl+R

1. Press `Ctrl+R`.
2. **Pass:** the status row (top 1 line) is replaced for exactly 2 seconds by the centered blue-bold text `[ Ctrl+R search ] deferred to v0.2.0`. After 2 s, the status row restores.
3. **Fail:** no toast, toast permanent, toast wrong color, toast takes focus from input.

### NO_COLOR=1 compatibility

1. Launch with `NO_COLOR=1 ./target/release/helios`.
2. **Pass:** no ANSI color escapes in the rendered frame (pipe to `cat -v` to confirm — no `^[[` styling codes beyond cursor positioning). Bold/dim modifiers may still apply. Status glyphs (`✓ ✗ ⏳ ⊘` and the Phase Wheel glyphs `◌ ◯ ◎ ◉ ⊙ ▖ ▘ ▝ ▗`) still render — the glyph set alone communicates state (UI-SPEC §3).
3. **Fail:** color escapes present, or glyphs stripped/mojibake.

### Helios Phase Wheel (D-39) — signature spinner

Two separate rows assert brand identity:

- **Row 10 (default idle):** spinner glyph cycles `◌ → ◯ → ◎ → ◉ → ⊙ → ◉ → ◎ → ◯` every 80 ms in amber (ANSI `#FFB000` or closest 256-color match). The peak frame MUST be `⊙` (astrological sun — the logo).
- **Row 11 (Act phase, tool running):** the transcript tool-card glyph cycles `▖ → ▘ → ▝ → ▗` in cyan. This is deliberately NOT braille — "every other CLI uses braille for work; Helios Act is quadrant blocks" (UI-SPEC §4.1).

**Fail** (either row): a generic braille spinner `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` means the Phase Wheel did not install — that's an anti-brand regression that must block the release.

### Windows Terminal (optional)

Alpha is macOS/Linux-first. If a Windows tester is available, run under Windows Terminal + PowerShell:

1. In TUI idle, press Shift+Tab → permission mode cycles default → plan → bypass → default.
2. If Shift+Tab is consumed by the terminal shell (known Windows Terminal behaviour), press `Alt+m` — the D-38 fallback binding should cycle the same modes.
3. **Pass:** at least one of the two bindings cycles modes.
4. **Fail:** neither binding reaches the TUI.

If no Windows hardware is available, mark the row "n/a" for this release — the 09-06 scorecard tracks this as a known gap per D-38.

---

## Sign-off

- Date: `____________`
- Helios version (`git rev-parse HEAD`): `____________`
- Tester: `____________`
- Terminals actually exercised: ☐ xterm ☐ iTerm2 ☐ tmux-over-SSH ☐ Windows Terminal
- Known failures / deferred rows: `____________`

Paste this sign-off block into the release PR description under "TUI manual verification".

---

*Document authored by plan 09-05 (TUI-05 completion gate). Row set frozen by UI-SPEC §12; update both files in lockstep if the manual-test surface changes.*
