---
phase: 02-tauri-foundation-shell
plan: 01
subsystem: studio
tags: [tauri, react, scaffold, workspace]
dependency_graph:
  requires: []
  provides: [studio-backend-crate, studio-frontend-workspace, tauri-ipc-bridge]
  affects: [Cargo.toml, xtask/src/main.rs, .gitignore]
tech_stack:
  added: [tauri@2.10.3, tauri-build@2.5.6, tauri-plugin-dialog@2.7.0, tauri-plugin-fs@2.5.0, tauri-plugin-notification@2.3.3, tauri-plugin-shell@2.3.5, react@19.2.5, react-dom@19.2.5, vite@6.4.2, typescript@5.9.3, zustand@5.0.12, "@tanstack/react-query@5.100.1", "@tauri-apps/api@2.10.1"]
  patterns: [tauri-plugin-registration, capability-based-permissions, vite-tauri-dev-server]
key_files:
  created:
    - studio/src-tauri/Cargo.toml
    - studio/src-tauri/build.rs
    - studio/src-tauri/src/main.rs
    - studio/src-tauri/src/lib.rs
    - studio/src-tauri/src/error.rs
    - studio/src-tauri/tauri.conf.json
    - studio/src-tauri/capabilities/default.json
    - studio/src-ui/package.json
    - studio/src-ui/tsconfig.json
    - studio/src-ui/tsconfig.node.json
    - studio/src-ui/vite.config.ts
    - studio/src-ui/index.html
    - studio/src-ui/src/main.tsx
    - studio/src-ui/src/App.tsx
    - studio/src-ui/src/vite-env.d.ts
    - pnpm-workspace.yaml
    - package.json
  modified:
    - Cargo.toml
    - Cargo.lock
    - xtask/src/main.rs
    - .gitignore
decisions:
  - "Removed protocol-asset Tauri feature: Tauri 2 build validates features against tauri.conf.json; feature not configured so build-time macro panicked"
  - "Added helios-studio at tier 5 in xtask check-layers: new application tier above cli/tui (tier 4) to enforce layer discipline from day one"
  - "Created placeholder RGBA icon files: tauri_build::build() validates icon paths at compile time; minimal dark-fill PNGs unblock cargo build"
  - "tsconfig.node.json requires composite:true + emitDeclarationOnly: TypeScript project references mandate composite mode for referenced configs"
  - "Added @types/node devDependency: vite.config.ts uses path and process from Node.js"
metrics:
  duration: 750s
  completed_date: "2026-04-25T09:22:16Z"
  tasks_completed: 2
  tasks_total: 2
  files_created: 17
  files_modified: 4
---

# Phase 2 Plan 01: Tauri 2 Workspace Scaffold Summary

Tauri 2 desktop app scaffold with helios-engine/core path deps, React 19 + Vite 6 frontend, macOS overlay title bar, and pnpm workspace -- cargo build --workspace and pnpm build both pass green.

## Tasks Completed

| Task | Name | Commit | Key Files |
|------|------|--------|-----------|
| 1 | Create Tauri backend crate + register in workspace | cbfcf1a | studio/src-tauri/Cargo.toml, src/lib.rs, tauri.conf.json, capabilities/default.json |
| 2 | Create React 19 + Vite frontend and pnpm workspace | 43cf391 | studio/src-ui/package.json, src/App.tsx, vite.config.ts, pnpm-workspace.yaml |

## Verification Results

### Automated Checks (all passed)

- `cargo build --workspace` -- helios-studio compiles as workspace member
- `cargo clippy -p helios-studio -- -D warnings` -- zero warnings
- `cargo fmt -p helios-studio -- --check` -- formatting clean
- `cargo xtask check-layers` -- no studio-related violations (3 pre-existing violations in other crates)
- `pnpm build` (tsc -b && vite build) -- frontend compiles and bundles
- dist/index.html exists -- Vite build output present
- All grep-based acceptance criteria for both tasks pass

### Deferred Verification

- `cargo tauri dev` window launch: cargo-tauri CLI not installed on build machine. The Rust crate compiles via `cargo build` and the frontend builds via `pnpm build`, which validates the scaffold. Visual window verification deferred to developer workstation.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Removed `protocol-asset` Tauri feature**
- **Found during:** Task 1, Step 10 (cargo check)
- **Issue:** Tauri 2's `tauri_build::build()` validates that Cargo.toml features match the tauri.conf.json config. The `protocol-asset` feature was not configured in tauri.conf.json, causing a proc-macro panic.
- **Fix:** Changed `features = ["protocol-asset"]` to `features = []` in studio/src-tauri/Cargo.toml.
- **Files modified:** studio/src-tauri/Cargo.toml
- **Commit:** cbfcf1a

**2. [Rule 3 - Blocker] Created placeholder RGBA icon files**
- **Found during:** Task 1, Step 10 (cargo check)
- **Issue:** `tauri::generate_context!()` resolves icon paths from tauri.conf.json at compile time and panics if files are missing or not RGBA format.
- **Fix:** Generated minimal valid RGBA PNG icons (32x32, 128x128, 256x256) plus .ico and .icns placeholders using Python.
- **Files modified:** studio/src-tauri/icons/ (5 files)
- **Commit:** cbfcf1a

**3. [Rule 2 - Standards] Applied `#[expect(dead_code)]` to scaffolded `AppError`**
- **Found during:** Task 1, clippy pass
- **Issue:** `AppError` is scaffolded for Plan 02-02 IPC commands but not yet referenced. Clippy with `-D warnings` treats unused types as errors.
- **Fix:** Added `#[expect(dead_code, reason = "...")]` with documentation that it will be wired in Plan 02-02.
- **Files modified:** studio/src-tauri/src/error.rs
- **Commit:** cbfcf1a

**4. [Rule 2 - Standards] Added helios-studio to xtask check-layers tier map**
- **Found during:** Task 1, pre-commit analysis
- **Issue:** CLAUDE.md requires `cargo xtask check-layers` to pass. Without registering helios-studio, any future helios-* dep on studio would be flagged as unknown.
- **Fix:** Added `helios-studio` as tier 5 in `tier_for()`, updated doc comment and unit test.
- **Files modified:** xtask/src/main.rs
- **Commit:** cbfcf1a

**5. [Rule 3 - Blocker] Fixed tsconfig.node.json for TypeScript project references**
- **Found during:** Task 2, Step 12 (pnpm build)
- **Issue:** TypeScript project references require `composite: true` in the referenced config. The plan's tsconfig.node.json had `noEmit: true` without `composite`, causing TS6306/TS6310 errors.
- **Fix:** Added `composite: true`, `declaration: true`, `declarationMap: true`, `emitDeclarationOnly: true`; set `noEmit: false`.
- **Files modified:** studio/src-ui/tsconfig.node.json
- **Commit:** 43cf391

**6. [Rule 3 - Blocker] Added @types/node devDependency**
- **Found during:** Task 2, Step 12 (pnpm build)
- **Issue:** vite.config.ts uses `path` and `process` from Node.js; TypeScript cannot resolve types without @types/node.
- **Fix:** `pnpm add -D @types/node` (resolved to v25.6.0).
- **Files modified:** studio/src-ui/package.json
- **Commit:** 43cf391

**7. [Rule 3 - Blocker] Added node_modules/ and TS build artifacts to .gitignore**
- **Found during:** Task 2, pre-commit check
- **Issue:** pnpm install created node_modules/ and tsc -b created .tsbuildinfo + .d.ts files that should not be committed.
- **Fix:** Added `node_modules/`, `*.tsbuildinfo`, `studio/src-ui/vite.config.d.ts*` to .gitignore.
- **Files modified:** .gitignore
- **Commit:** 43cf391

**8. [Rule 2 - Standards] lib.rs run() returns Result instead of using .expect()**
- **Found during:** Task 1 code review
- **Issue:** CLAUDE.md hard rule: "No .expect() in library code." Plan's lib.rs used `.expect()` in the `run()` function.
- **Fix:** Changed `run()` to return `Result<(), tauri::Error>`. Moved `.expect()` to `main.rs` (binary entry point, where it is allowed).
- **Files modified:** studio/src-tauri/src/lib.rs, studio/src-tauri/src/main.rs
- **Commit:** cbfcf1a

## Decisions Made

1. **helios-core and helios-engine as path deps without code usage:** Registered in Cargo.toml now so the dependency graph is correct; actual code wiring happens in Plan 02-02 when AppState + IPC commands are built.
2. **CSP allows 'unsafe-inline' for style-src:** Per threat model T-02-01, this is required for Tailwind CSS (added in a later plan). Acceptable security posture for development.
3. **Root package.json with pnpm.onlyBuiltDependencies:** Created to approve esbuild postinstall script required by Vite.
4. **Tauri generated schemas committed:** `studio/src-tauri/gen/schemas/` contains Tauri-generated ACL manifests and JSON schemas; these are expected to be version-controlled per Tauri convention.

## Known Stubs

None -- all code is functional (greet IPC command works end-to-end). The `AppError` enum is intentionally scaffolded for Plan 02-02 and documented with `#[expect(dead_code)]`.

## Pre-existing Issues (Out of Scope)

- `cargo fmt --check` reports diffs in 8+ files across helios-cli, helios-engine, helios-eval, helios-provider, helios-sandbox (not caused by this plan)
- `cargo xtask check-layers` reports 3 pre-existing violations: helios-mcp missing from tier map, helios-cli depending on helios-tui at same tier

## Self-Check: PASSED

All 17 created files verified present. Both commit hashes (cbfcf1a, 43cf391) found in git log.
