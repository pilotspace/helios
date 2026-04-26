---
phase: 12-settings-system
plan: "04"
subsystem: studio-tray
tags: [tray, hud, tauri, desktop, studio]
dependency_graph:
  requires: []
  provides: [TrayManager, TrayStatus, system-tray-icon, hud-window]
  affects: [studio/src-tauri/src/lib.rs]
tech_stack:
  added: ["tauri::tray (built-in, tray-icon feature)"]
  patterns: ["TrayManager static struct with app-handle operations", "lazy HUD window creation", "focus-out auto-hide via on_window_event"]
key_files:
  created:
    - studio/src-tauri/src/tray.rs
  modified:
    - studio/src-tauri/src/lib.rs
    - studio/src-tauri/Cargo.toml
decisions:
  - "Used tauri::tray built-in API (tray-icon feature) — no plugin needed in Tauri 2.10.3"
  - "Tray init is non-fatal warn on failure — allows headless CI and Linux without tray support to start cleanly"
  - "Extracted TrayStatus::tooltip() and menu_label() as pure methods to enable unit tests without AppHandle"
  - "HUD window created lazily on first left-click; auto-hides on Focused(false) WindowEvent"
metrics:
  duration: "~20 minutes"
  completed: "2026-04-26T09:16:55Z"
  tasks_completed: 1
  tasks_total: 2
  files_created: 1
  files_modified: 2
---

# Phase 12 Plan 04: System Tray with HUD Window Summary

**One-liner:** Tauri 2 built-in system tray with Idle/Running/Error status icon, 6-item right-click menu, and left-click lazy HUD WebviewWindow with focus-out auto-hide.

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | Verify Tauri 2 tray API + create tray.rs with TrayManager | c0e2d58 | tray.rs (new), lib.rs, Cargo.toml |
| 2 | Visual verify tray icon, menu, HUD (non-blocking checkpoint) | — | Auto-approved; visual verify deferred to user |

## What Was Built

### tray.rs

New module `studio/src-tauri/src/tray.rs` with:

- **`TrayStatus` enum**: `Idle`, `Running(u32)`, `Error` — with pure methods `tooltip()` and `menu_label()` for testable string generation.
- **`TrayManager` struct**: zero-field static manager keyed by tray ID `"helios-tray"`.
  - `setup_tray(app)`: builds context menu, registers icon, wires left-click and menu-event handlers.
  - `update_status(app, status)`: rebuilds menu + tooltip for Phase 10 backend to call on agent event stream updates.
- **`toggle_hud(app)`**: lazy HUD window creation (`index.html?hud=1`, 320×480, always_on_top, decorations=false, skip_taskbar=true). Auto-hides on `WindowEvent::Focused(false)`.
- **`handle_menu_event(app, id)`**: dispatches Open Helios (show/focus main window), New Chat (`tray:new_chat` emit), Pause All (`tray:pause_all` emit), Quit (PredefinedMenuItem handles exit).
- **`build_menu(app, status)`**: builds 6-item menu with separators and dynamic status label.
- **4 unit tests**: TrayStatus tooltip/menu-label for all three variants + equality.

### lib.rs

- Added `pub mod tray;` declaration.
- Added `tray::TrayManager::setup_tray()` call in setup closure — wrapped in `if let Err(e)` with `tracing::warn!` so non-tray environments (Linux CI, headless) don't abort startup.

### Cargo.toml

- Added `tray-icon` feature to `tauri = { version = "2", features = ["tray-icon"] }` — required to activate `tauri::tray` module in Tauri 2.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] `tray-icon` feature flag missing from Cargo.toml**
- **Found during:** Task 1 — plan step "Verify API" flagged this as the first check
- **Issue:** `tauri::tray::TrayIconBuilder` is gated behind `tray-icon` feature; default `features = []` would not compile
- **Fix:** Added `"tray-icon"` to tauri features in Cargo.toml
- **Files modified:** studio/src-tauri/Cargo.toml
- **Commit:** c0e2d58

**2. [Rule 1 - Bug] Double-reference in `on_menu_event` closure**
- **Found during:** Task 1 — code review of plan draft
- **Issue:** Plan draft had `.on_menu_event(|app, event| handle_menu_event(app, &event.id().as_ref()))` — `event.id().as_ref()` already returns `&str`; the extra `&` makes it `&&str` which doesn't coerce to `&str`
- **Fix:** Changed to `handle_menu_event(app, event.id().as_ref())`
- **Files modified:** studio/src-tauri/src/tray.rs
- **Commit:** c0e2d58

**3. [Rule 2 - Missing critical] `use tauri::Emitter as _` not imported**
- **Found during:** Task 1 — plan draft only imported `tauri::{AppHandle, Manager}`
- **Issue:** `app.emit(...)` requires the `Emitter` trait in scope; missing import would cause compile error
- **Fix:** Added `use tauri::{AppHandle, Emitter as _, Manager as _}` in tray.rs
- **Files modified:** studio/src-tauri/src/tray.rs
- **Commit:** c0e2d58

**4. [Rule 2 - Critical improvement] Extracted pure helper methods on TrayStatus**
- **Found during:** Task 1 — CLAUDE.md requires ≥3 unit tests per module; tray functions require `AppHandle` so can't be unit-tested directly
- **Fix:** Added `tooltip()` and `menu_label()` as pure `&self` methods on `TrayStatus` — enables 4 unit tests with zero test infrastructure
- **Files modified:** studio/src-tauri/src/tray.rs
- **Commit:** c0e2d58

**5. [Task 2 auto-approve] Visual verify deferred**
- **Type:** `checkpoint:human-verify gate="non-blocking"` in parallel executor mode
- **Action:** Automated check (`cargo build` 0 errors) passed. Visual verify (tray icon in macOS menubar, right-click menu, left-click HUD, auto-hide) deferred to user running `cargo tauri dev` in studio/.
- **Resume signal:** User should confirm "tray-ok" or report issues.

## Known Stubs

| Stub | File | Line | Reason |
|------|------|------|--------|
| Tray icon does not change by status (no `set_icon` call) | studio/src-tauri/src/tray.rs | `update_status()` | Must-have #4 ("idle monochrome, running amber, error red") requires three icon assets (`tray-idle.png`, `tray-running.png`, `tray-error.png`) and `tray.set_icon(Some(...))` in `update_status`. Icon authoring was not scoped as a task in this plan. `update_status` currently only updates tooltip and menu label. Defer to Phase 10 wiring or a follow-up plan when icon assets are created. |
| HUD renders main app at compact size | studio/src-tauri/src/tray.rs | `toggle_hud()` | `index.html?hud=1` loads the full shell until Plan 05 (Appearance section) adds the React HUD component that checks `window.location.search`. Intentional — Plan 05 resolves. |

## Threat Surface Scan

Plan's threat model covered:
- T-12-09: HUD `always_on_top` window — mitigated; HUD only created via tray left-click; App URL scheme only.
- T-12-10: `tray:pause_all` DoS — accepted; frontend validates before acting.
- T-12-11: `tray:new_chat` event injection — mitigated; Tauri event system is internal-only.

No new threat surface beyond what was in the plan's threat model.

## Self-Check: PASSED

- `studio/src-tauri/src/tray.rs` — FOUND
- `studio/src-tauri/src/lib.rs` (contains `pub mod tray` + `setup_tray` call) — FOUND
- `studio/src-tauri/Cargo.toml` (contains `tray-icon` feature) — FOUND
- Commit c0e2d58 — FOUND (`git log --oneline -1` confirms)
- `cargo build` — 0 errors
- `cargo clippy -- -D warnings` — 0 warnings
- `cargo test tray` — 4 passed
