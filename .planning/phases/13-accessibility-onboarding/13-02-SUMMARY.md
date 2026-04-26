---
phase: 13-accessibility-onboarding
plan: "02"
subsystem: studio-updater
tags: [auto-updater, tauri-plugin-updater, tdd, accessibility, settings]
dependency_graph:
  requires: []
  provides:
    - check_for_updates IPC command
    - install_update IPC command
    - UpdaterToast component
    - Settings → General → About panel with update check
    - Launch-time silent update check
  affects:
    - studio/src-tauri/src/lib.rs
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/App.tsx
    - studio/src-ui/src/components/settings/SettingsPanel.tsx
tech_stack:
  added:
    - tauri-plugin-updater = "2.10.1"
  patterns:
    - TDD RED/GREEN for UpdaterToast
    - specta::specta for TypeScript codegen of Rust commands
    - sonner toast.custom() for non-blocking toast display
    - serde internally-tagged enum for UpdateCheckResult
key_files:
  created:
    - studio/src-tauri/src/services/updater.rs
    - studio/src-ui/src/components/updater/UpdaterToast.tsx
    - studio/src-ui/src/components/updater/index.ts
    - studio/src-ui/src/components/settings/AboutSection.tsx
  modified:
    - studio/src-tauri/Cargo.toml
    - studio/src-tauri/tauri.conf.json
    - studio/src-tauri/capabilities/default.json
    - studio/src-tauri/src/services/mod.rs
    - studio/src-tauri/src/lib.rs
    - studio/src-ui/src/App.tsx
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/components/settings/SettingsPanel.tsx
    - studio/src-ui/src/ipc/bindings.ts
decisions:
  - "Target SettingsPanel not SettingsOverlay: Plan 12-05 replaced SettingsOverlay as live component; plan text referenced the wrong file. About section added as new nav item under existing General group in NAV_CONFIG."
  - "updater:default capability permission added to default.json: Tauri v2 requires explicit capability grants for plugin IPC; without this the plugin resolves at compile time but fails at runtime."
  - "Placeholder pubkey in tauri.conf.json: Real keypair must be generated with cargo tauri signer generate and set in CI (per user_setup instructions in plan frontmatter)."
  - "Launch-time check wired in Shell.tsx useEffect: missing from plan tasks but required by SHL-07 must-have; added as Rule 2 deviation."
  - "Toaster mounted in App.tsx: required for sonner toast.custom() calls to render; not in original plan files_modified list."
metrics:
  duration_minutes: 30
  completed_date: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_created: 4
  files_modified: 9
---

# Phase 13 Plan 02: Auto-Updater Service + UpdaterToast — Summary

**One-liner:** `tauri-plugin-updater` wired end-to-end with `check_for_updates` + `install_update` IPC commands, `UpdaterToast` component (320px, accent left-border, role=status), Settings General "About" tab, and launch-time silent update check via sonner toast.

---

## Tasks Completed

| Task | Name | Commit | Files |
|------|------|--------|-------|
| 1 | RED — Failing tests for UpdaterToast | `5f6b665` | `UpdaterToast.test.tsx` |
| 2 | GREEN — Full implementation | `c59ef83` | 13 files created/modified |

---

## TDD Gate Compliance

- **RED gate:** `test(updater): add failing tests for UpdaterToast` — `5f6b665`
- **GREEN gate:** `feat(updater): implement auto-updater service + UpdaterToast + Settings About tab` — `c59ef83`
- All 10 `UpdaterToast` tests pass in GREEN phase.

---

## Success Criteria Verification

- [x] `tauri-plugin-updater` uncommented and registered in Tauri builder (`.plugin(tauri_plugin_updater::Builder::new().build())`)
- [x] `check_for_updates` + `install_update` commands exposed via IPC (specta codegen, bindings.ts regenerated)
- [x] `UpdaterToast` matches UI-SPEC: 320px, 2px left accent border `#E8833A`, `role="status"`, `aria-live="polite"`, Install & Relaunch + Later CTAs
- [x] Settings General tab → "About" item with `Check for Updates` button, spinner during check, inline state feedback, `Reset onboarding tips` button
- [x] Launch-time silent update check (2s delay, non-blocking, error swallowed per T-13-05)
- [x] `cargo check -p helios-studio` passes
- [x] `cargo clippy -p helios-studio -- -D warnings` passes
- [x] All `UpdaterToast` tests pass (10/10)

---

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 — Blocking] Targeted live component SettingsPanel instead of SettingsOverlay**
- **Found during:** Task 2 Step 8
- **Issue:** Plan Task 2 step 8 references `SettingsOverlay.tsx`, but Phase 12 Plan 12-05 replaced it with `SettingsPanel.tsx`. `SettingsOverlay` is no longer rendered in `Shell.tsx`. Adding the General tab to `SettingsOverlay` would ship dead code.
- **Fix:** Added `AboutSection` component and wired it as a new "About" nav item in `SettingsPanel.tsx`'s `NAV_CONFIG` under the existing "General" section group.
- **Files modified:** `studio/src-ui/src/components/settings/SettingsPanel.tsx`, `studio/src-ui/src/components/settings/AboutSection.tsx`

**2. [Rule 2 — Missing critical functionality] Added launch-time silent update check in Shell.tsx**
- **Found during:** Task 2 implementation review
- **Issue:** Plan must-haves state "Update check runs silently on launch (non-blocking)" but no task wired this in the frontend. Task 2 only added the IPC commands with no call site.
- **Fix:** Added `useEffect` in `Shell()` with 2-second delay calling `invoke("check_for_updates")` and displaying `UpdaterToast` via `sonner.toast.custom()` on `UpdateAvailable` result. Errors swallowed silently per T-13-05.
- **Files modified:** `studio/src-ui/src/components/layout/Shell.tsx`

**3. [Rule 2 — Missing critical functionality] Added Toaster mount in App.tsx**
- **Found during:** Task 2 — sonner toast.custom() requires `<Toaster />` in the render tree
- **Issue:** `Toaster` was not mounted anywhere in the app. Without it, `toast.custom()` calls have no container to render into.
- **Fix:** Added `import { Toaster } from "@/components/ui/sonner"` and `<Toaster position="bottom-right" />` to `App.tsx`.
- **Files modified:** `studio/src-ui/src/App.tsx`

**4. [Rule 2 — Missing critical functionality] Added `updater:default` to capabilities/default.json**
- **Found during:** Task 2 — Tauri v2 capability system
- **Issue:** `tauri-plugin-updater` requires explicit `updater:default` permission in the capability file. Without it, the plugin registers at compile time but IPC calls fail at runtime with a permissions error.
- **Fix:** Added `"updater:default"` to `studio/src-tauri/capabilities/default.json` permissions array.
- **Files modified:** `studio/src-tauri/capabilities/default.json`

---

## Known Stubs

| Stub | File | Line | Reason |
|------|------|------|--------|
| `handleResetOnboardingTips` clears localStorage keys but no tooltip system exists yet | `AboutSection.tsx` | ~75 | Plan 13-05 will wire contextual tooltip dismiss storage; function is correct shape but has no effect until tooltips exist |
| `pubkey: "PLACEHOLDER_REPLACE_WITH_GENERATED_PUBKEY"` | `tauri.conf.json` | — | Real keypair generated by user with `cargo tauri signer generate`; documented in plan `user_setup` |
| `endpoints: ["https://helios.app/releases/latest.json"]` | `tauri.conf.json` | — | Update server not yet live; `check_for_updates` will fail gracefully until deployed |

These stubs do not prevent the plan's goal from being achieved — the IPC commands, component, and Settings tab all work correctly. The stubs affect runtime behavior (update check returns error on missing server), which is expected and documented as T-13-05 (accepted risk).

---

## Threat Surface Scan

| Flag | File | Description |
|------|------|-------------|
| threat_flag: new-network-endpoint | `services/updater.rs` | Outbound HTTPS to `https://helios.app/releases/latest.json` on app launch; server unreachable is accepted per T-13-05; tampering mitigated by signature verification per T-13-03 |
| threat_flag: relaunch-trigger | `services/updater.rs::install_update` | App relaunch on IPC call; T-13-06 accepted (requires explicit "Install & Relaunch" user action) |

Both threats are already in the plan's `<threat_model>` register (T-13-03, T-13-05, T-13-06).

---

## Self-Check

### Files exist

- [x] `studio/src-tauri/src/services/updater.rs` — created
- [x] `studio/src-ui/src/components/updater/UpdaterToast.tsx` — created
- [x] `studio/src-ui/src/components/updater/index.ts` — created
- [x] `studio/src-ui/src/components/settings/AboutSection.tsx` — created
- [x] `studio/src-ui/src/components/updater/UpdaterToast.test.tsx` — created (Task 1)

### Commits exist

- [x] `5f6b665` — test(updater): add failing tests for UpdaterToast
- [x] `c59ef83` — feat(updater): implement auto-updater service + UpdaterToast + Settings About tab

## Self-Check: PASSED
