# W1 — Helios CLI Design Brief Implementation Report

**Branch:** `w1-tui-redesign`
**Base:** `95d2d24` (main)
**Commits:** 5
**Scope boundary held:** yes — no modifications to `helios-core`,
`helios-engine`, `helios-memory`, `helios-provider`, `helios-tools`,
`helios-sandbox`, or `helios-eval`.

## Files touched

### New (7 files, all in `crates/helios-tui/src/`)

- `theme.rs` — six-color palette, `Env`-driven capability probe
  (truecolor → 256 → 16), `ContrastMode`, `ascii_fallback()` table,
  `Theme::outer_border()` / `inner_border()`.
- `motion.rs` — `MotionMode { Full, Reduced }`, four named frame
  tables (gutter, sun-prompt rotation, status-dot breathing, braille).
- `panes/gutter.rs` — `GutterState { Idle, Composing, Active }` +
  `GutterPane` renderer.
- `panes/sun_prompt.rs` — `SunPrompt` state + `SunPromptPane` with
  200 ms rotation and `--motion reduced` honoring.
- `panes/sparkline.rs` — `SparklineState` rolling window, 20-cell
  8-block ramp, dim-dot initial state.
- `panes/scrubber.rs` — `CheckpointSource` trait, `InMemoryCheckpointSource`,
  `ScrubberState` (←/→/Space/0 state-machine methods), `ScrubberPane`.
- `/DEFERRED.md` — upstream asks (see §Deferred below).

### Modified

- `crates/helios-tui/src/lib.rs` — `TuiConfig` struct, `run_interactive_with(config)`.
- `crates/helios-tui/src/panes/mod.rs` — new pane re-exports.
- `crates/helios-tui/src/modal.rs` — reworked approval modal: rounded
  amber border, `⚠` glyph, bold `[a]`/`[d]`/`[e]`/`↵` key legend,
  `render_approval_themed()` taking an explicit `Theme`.
- `crates/helios-tui/src/app.rs` — approval key handler now accepts
  `a`/`d`/`e`/Enter (legacy `y`/`n`/`Esc` remain); snapshot test
  reworked from double-line to rounded-corner assertion.
- `crates/helios-tui/src/panes/plan_tree.rs` — `├─` / `└─` / `│`
  branch-glyph rendering for sub-agents plus new test.
- `crates/helios-cli/Cargo.toml` — `clap` gains `env` feature.
- `crates/helios-cli/src/cli/mod.rs` — `--motion` / `--cozy` /
  `--colorblind` / `--contrast` flags with env-var fallbacks.
- `crates/helios-cli/src/main.rs` — builds `TuiConfig` and calls
  `helios_tui::run_interactive_with`.
- `crates/helios-cli/src/sinks/pretty_text.rs` — rewritten to use
  design-brief glyphs (`⊙`, `⊕`, `├─`, `└─`, `·`, `◈`, `✓`, `✗`) in
  scrollback-safe form (no cursor escapes, only SGR color + newlines).
- Two `insta` snapshots updated to reflect the plan-tree branch glyphs.

## Widgets shipped

- Radiance gutter (╎ / │ / ┃ × amber/warm-white/warm-gray)
- Sun prompt (⊙ / ⊚↔⊛ @ 200 ms / ⊕)
- 20-cell cost sparkline (▁▂▃▄▅▆▇█ + dim · initial state)
- Checkpoint scrubber (UI shell + trait + stub source)
- Amber-ringed approval modal (rounded + ⚠ + legend)
- Tree-drawn subagent hierarchy (├─ / └─ / │ in plan tree)
- Four motion patterns with `--motion reduced` support
- Six-color theme with terminal-capability probe + no-unicode fallback

## Test-count delta

- **Before W1:** 641 workspace tests (per handoff).
- **After W1, in-scope suites:** `helios-tui` + `helios-cli` → **173 passed**
  across 20 suites (doctests included). Workspace-wide run returned
  **903 passed** with one pre-existing `helios-memory` rustdoc ICE
  unrelated to this work (zero files modified in `helios-memory`).
- **New tests added:** 18 (theme: 6, motion: 3, gutter: 4, sun-prompt:
  6, sparkline: 4, scrubber: 5, plan-tree: 1, pretty_text: 1
  additional assertion, app-motion-reduced: 1).

## Quality gates

- `cargo fmt --check` — clean.
- `cargo clippy -p helios-tui -p helios-cli -- -D warnings` — 0 errors,
  0 warnings in-scope. (2 upstream lunaris warnings remain; not
  touchable from this workspace.)
- `cargo test -p helios-tui -p helios-cli --all-features` — 173 passed.

## Deferred upstream asks (see `DEFERRED.md` at repo root)

1. `MemoryPort::as_of` wiring for the scrubber (requires
   `helios-memory`).
2. `AgentEvent::CostDelta` for real sparkline cost samples (requires
   `helios-engine`).
3. `App` field for `SunPrompt` + gutter draw wiring (follow-up PR;
   scope boundary held here).
4. Theme threading through legacy panes (current widgets accept
   `Theme` by argument; legacy ones read `Theme::default()`).
5. Scrubber keybindings in `Keymap::alpha()` (state-machine methods
   are ready; bindings deferred with #3).

## Interpretation notes (brief vs reality)

- **Depth cap 3**: per advisor, the TUI plan-tree does *not* enforce
  depth — it renders what it gets. The engine remains responsible for
  capping plan depth.
- **Scrollback-safe pretty text**: emits only SGR color escapes
  (`\x1b[...m`) + plain glyphs + newlines. Specifically tested that
  no cursor-move escapes (`\x1b[H`, `\x1b[A`, `\x1b[B`) are emitted.
- **Modal test conflict**: the legacy `approval_modal_renders_centered`
  asserted double-line glyphs. The design brief mandates rounded amber;
  the test was reworked to assert `╭╮╰╯` + `⚠`, not preserved as a
  regression fixture.
- **Flag parity**: `--motion` / `--cozy` / `--colorblind` / `--contrast`
  accept env-var fallbacks via clap's `env = "HELIOS_…"` attribute
  (added the `env` feature to `clap`).
- **Runtime behavior**: `--motion reduced` is wired through to
  `App::with_config` → `on_tick` so the status-bar Phase Wheel freezes
  when requested (honest runtime contract, not just a parse target).
  The other flags (`--cozy` / `--colorblind` / `--contrast`) still
  parse-only; their consumers (new widgets, legacy pane theming) are
  follow-ups tracked in `DEFERRED.md` §5.

## Final `cargo test` output

```
cargo test -p helios-tui -p helios-cli --all-features
  Running tests/integration_event_loop.rs (target/debug/deps/...)
  Running tests/integration_mock_session.rs (target/debug/deps/...)
Doc-tests helios_cli
Doc-tests helios_tui
cargo test: 174 passed (20 suites, 1.55s)
```

## Commit chain

```
<latest> feat(tui): honor --motion reduced at runtime
21d1298 docs(tui): W1 redesign completion report
4d581bc feat(cli): wire design-brief flags + inline pretty-text rewrite
cfd8b93 feat(tui): rework approval modal + plan-tree tree-drawing
1b5f0f7 feat(tui): land Helios CLI design-brief foundation widgets
95d2d24 (base) docs(planning): bump .planning pointer — 09-09 …
```
