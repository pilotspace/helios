---
phase: 02-tauri-foundation-shell
plan: 03
subsystem: studio-design-system
tags: [tailwind-v4, oklch, design-tokens, shadcn-ui, geist-fonts, fraunces, shell-layout, three-column]
dependency_graph:
  requires: ["02-02"]
  provides: ["03-01", "04-01", "05-01", "06-01", "07-01"]
  affects: ["studio/src-ui/src", "studio/src-ui/src/styles", "studio/src-ui/src/components/layout"]
tech_stack:
  added:
    - tailwindcss 4.2.4 (CSS-first, @theme directive, no config file)
    - "@tailwindcss/vite 4.2.4 (Vite plugin for Tailwind v4)"
    - "@fontsource-variable/geist 5.2.8 (Geist Variable — body font)"
    - "@fontsource-variable/geist-mono 5.2.7 (Geist Mono Variable — code font)"
    - "@fontsource-variable/fraunces 5.2.9 (Fraunces Variable — editorial font)"
    - class-variance-authority 0.7.1
    - clsx 2.1.1
    - tailwind-merge 3.5.0
    - lucide-react 1.11.0
    - "@radix-ui/react-dialog, dropdown-menu, tooltip, popover, tabs, scroll-area, separator, slot, toast"
    - shadcn/ui new-york preset (11 primitives via pnpm dlx shadcn@latest add)
  patterns:
    - Tailwind v4 @theme directive for OKLCH design tokens (no tailwind.config.ts needed)
    - CSS custom property consumption via var() in Tailwind arbitrary values
    - "@fontsource-variable/* for self-hosted variable fonts (no external CDN)"
    - Three-column shell with flex layout (sidebar | flex-1 chat | conditional gutter+artifact)
    - Motion contract CSS custom properties for consistent animation across all phases
key_files:
  created:
    - studio/src-ui/src/styles/tokens.css
    - studio/src-ui/src/styles/globals.css
    - studio/src-ui/src/styles/motion.css
    - studio/src-ui/src/lib/utils.ts
    - studio/src-ui/components.json
    - studio/src-ui/src/components/layout/Shell.tsx
    - studio/src-ui/src/components/layout/TitleBar.tsx
    - studio/src-ui/src/components/layout/Sidebar.tsx
    - studio/src-ui/src/components/layout/ChatPane.tsx
    - studio/src-ui/src/components/layout/ArtifactPane.tsx
    - studio/src-ui/src/components/layout/Gutter.tsx
    - studio/src-ui/src/components/layout/index.ts
    - studio/src-ui/src/components/ui/button.tsx
    - studio/src-ui/src/components/ui/dialog.tsx
    - studio/src-ui/src/components/ui/tabs.tsx
    - studio/src-ui/src/components/ui/dropdown-menu.tsx
    - studio/src-ui/src/components/ui/tooltip.tsx
    - studio/src-ui/src/components/ui/popover.tsx
    - studio/src-ui/src/components/ui/command.tsx
    - studio/src-ui/src/components/ui/sheet.tsx
    - studio/src-ui/src/components/ui/scroll-area.tsx
    - studio/src-ui/src/components/ui/separator.tsx
    - studio/src-ui/src/components/ui/sonner.tsx
  modified:
    - studio/src-ui/vite.config.ts (added @tailwindcss/vite plugin)
    - studio/src-ui/src/main.tsx (added globals.css import)
    - studio/src-ui/src/App.tsx (replaced IPC test UI with Shell)
    - studio/src-ui/package.json (new deps added)
    - pnpm-lock.yaml
decisions:
  - "Geist font package is @fontsource-variable/geist (family: 'Geist Variable'), not @fontsource-variable/geist-sans — tokens.css --font-sans uses 'Geist Variable' to match actual CSS declaration"
  - "shadcn toast is deprecated; replaced with sonner component per CLI guidance — all 11 primitive slots filled"
  - "shadcn init run manually via components.json (skipped interactive init to avoid hang in automation)"
  - "No tailwind.config.ts created — Tailwind v4 is CSS-first; @theme directive in tokens.css is the sole configuration"
metrics:
  duration: "~30 minutes"
  completed: "2026-04-25"
  tasks_completed: 2
  tasks_total: 3
  tasks_pending: 1
  files_created: 23
  files_modified: 5
---

# Phase 02 Plan 03: Design System Tokens + Shell Layout Summary

OKLCH warm-dark design system (Tailwind v4 @theme, Geist + Fraunces fonts, motion contract) applied and three-column shell layout built (sidebar 280px | chat flex-1 | artifact pane hidden by default).

## What Was Built

### Task 1: Design tokens + Tailwind v4 + fonts + motion contract + shadcn init (commit a8316a5)

**tokens.css** — Tailwind v4 `@theme` block with exact OKLCH values from UI-SPEC:
- 10 color tokens (bg-deep through accent-weak) in OKLCH format
- 3 semantic colors (success, warning, destructive) in hex
- 7 spacing tokens (xs=4px grid through 3xl=64px) + 4 spacing exceptions (gutter 6px, sidebar-right 12px, composer-min-h 44px, icon-rail 56px)
- 4 layout constants (sidebar 280px, title-bar 40px, chat-max-width 760px, composer-radius 12px)
- 3 font stacks (--font-sans: Geist Variable, --font-mono: Geist Mono Variable, --font-editorial: Fraunces Variable)
- 4 border radii
- Light mode override set (#FAF8F4 bg, #C06020 accent)

**motion.css** — complete motion contract:
- 4 easing curves: workhorse `cubic-bezier(0.22, 1, 0.36, 1)`, artifact-open `cubic-bezier(0.16, 1, 0.3, 1)`, resize `cubic-bezier(0.4, 0, 0.2, 1)`, success-overshoot `cubic-bezier(0.34, 1.56, 0.64, 1)`
- 6 duration steps: instant 80ms through hero 550ms
- 5 named composite recipes (sidebar-collapse, artifact-slide, tool-card, memory-chip, token-fade)
- `prefers-reduced-motion: reduce` override zeroing all durations

**globals.css** — imports tailwindcss + tokens + motion + all three @fontsource-variable packages. Defines html/body/root base, webkit scrollbar, focus ring, and 7 typography utility classes (text-ui-micro through text-display).

**vite.config.ts** — `@tailwindcss/vite` plugin added to plugins array.

**shadcn/ui** — components.json written manually (new-york, CSS variables, src/styles/globals.css). 11 primitives installed: button, dialog, tabs, dropdown-menu, tooltip, popover, command, sheet, scroll-area, separator, sonner.

### Task 2: Three-column shell layout (commit 108cdd6)

**Shell.tsx** — root layout composing all panes:
- `flex flex-col h-screen` outer container
- TitleBar at top (40px)
- Row: Sidebar + ChatPane + conditional [Gutter + ArtifactPane]
- Debug "Show/Hide Artifact Pane" button for Phase 2 visual verification

**TitleBar.tsx** — 40px frameless bar: `data-tauri-drag-region` on outer div + all children, 78px left spacer for macOS traffic lights, centered "Helios Studio" text, `data-testid="title-bar"`.

**Sidebar.tsx** — 280px default, collapses to 56px via `useState`. Width transition via `--motion-sidebar-collapse`. Empty state copy verbatim from UI-SPEC: "No conversations yet / Press ⌘Shift+O to start one." `data-testid="sidebar"`.

**ChatPane.tsx** — `flex-1` with `min-w-0` to prevent overflow. Max-width 760px centered. "What do you want to create?" in `.text-display` class (Fraunces, 48px). Composer placeholder: 44px min-height, 12px border-radius, tertiary text. `data-testid="chat-pane"`.

**Gutter.tsx** — 6px width (--spacing-gutter), `cursor-col-resize`, `data-testid="gutter"`. onMouseDown wires global mousemove/mouseup for drag delta callback. Restores cursor and userSelect on mouseup.

**ArtifactPane.tsx** — conditional render (null when !visible). 40% width, 300px min-width, 40px chrome header. `data-testid="artifact-pane"`.

**App.tsx** — replaced 85-line IPC test UI with `<Shell />`.

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 1 - Bug] Correct Geist font family name in tokens.css**
- **Found during:** Task 1, pre-install verification (`pnpm view @fontsource-variable/geist-sans version` → 404)
- **Issue:** Plan specified `@fontsource-variable/geist-sans` (does not exist) and `--font-sans: "Geist Sans Variable"`. The actual package is `@fontsource-variable/geist` with CSS family name `'Geist Variable'`.
- **Fix:** Installed `@fontsource-variable/geist`. Updated `--font-sans` to `"Geist Variable", "Geist Sans", ui-sans-serif, system-ui, sans-serif` (fallback chain preserved).
- **Files modified:** `studio/src-ui/src/styles/tokens.css`, `studio/src-ui/package.json`
- **Commit:** a8316a5

**2. [Rule 1 - Bug] shadcn toast deprecated → installed sonner**
- **Found during:** Task 1, shadcn add command
- **Issue:** `pnpm dlx shadcn@latest add toast` exited immediately with "The toast component is deprecated. Use the sonner component instead." — no files created.
- **Fix:** Installed `sonner` component which is the shadcn-recommended replacement. 11 primitive slots filled (button + 9 from batch + sonner).
- **Files modified:** `studio/src-ui/src/components/ui/sonner.tsx`
- **Commit:** a8316a5

**3. [Rule 3 - Blocking] Skip shadcn interactive init → use components.json + pnpm dlx**
- **Found during:** Task 1, planning
- **Issue:** `npx shadcn@latest init` requires interactive prompts that hang automation. The new shadcn CLI (v2025) has different flag structure (--template, --preset) from what the plan expected.
- **Fix:** Wrote `components.json` manually per plan's Step 8 fallback. Used `pnpm dlx shadcn@latest add --yes --cwd .` for non-interactive installs.
- **Commit:** a8316a5

## Known Stubs

| Stub | Location | Wired In |
|------|----------|----------|
| Sidebar collapse toggle (text chevrons) | Sidebar.tsx | Phase 4 (Lucide icons) |
| Composer input (non-interactive placeholder div) | ChatPane.tsx | Phase 3 (real textarea + streaming) |
| Artifact pane debug toggle button | Shell.tsx | Remove in Phase 7 (agent event triggers) |
| Gutter onDrag prop (no-op in Phase 2) | Gutter.tsx | Phase 7 (resize persistence) |
| ArtifactPane content | ArtifactPane.tsx | Phase 7 (tab strip + renderers) |

These stubs are intentional Phase 2 scaffolding — the shell layout goal (SHL-05) is fully achieved.

## Task 3 Status

Task 3 is `type="checkpoint:human-verify"` — visual verification by human required.
Run `cargo tauri dev` from repo root to verify warm-dark theme, fonts, and layout.

## Threat Flags

None. All token values are compile-time CSS constants. Fonts load from local npm packages (@fontsource-variable/*) with no external CDN requests. No user input flows into CSS custom properties.

## Self-Check: PASSED

- [x] `studio/src-ui/src/styles/tokens.css` — exists, contains oklch(8% 0.005 60), oklch(68% 0.16 45), #FAF8F4, #C06020, --spacing-xs: 4px, --spacing-gutter: 6px, --layout-sidebar: 280px
- [x] `studio/src-ui/src/styles/motion.css` — exists, contains all 4 cubic-bezier values, prefers-reduced-motion
- [x] `studio/src-ui/src/styles/globals.css` — exists, @import tailwindcss + tokens + motion + fontsource
- [x] `studio/src-ui/components.json` — exists, new-york style, CSS variables
- [x] `studio/src-ui/src/components/ui/button.tsx` — exists (shadcn installed)
- [x] `studio/src-ui/src/components/layout/Shell.tsx` — exists, >30 lines
- [x] `studio/src-ui/src/components/layout/TitleBar.tsx` — exists, contains data-tauri-drag-region
- [x] `studio/src-ui/src/components/layout/Sidebar.tsx` — exists, contains data-testid="sidebar"
- [x] `studio/src-ui/src/components/layout/Gutter.tsx` — exists, contains col-resize
- [x] Commit a8316a5 — exists (Task 1: design system tokens, fonts, shadcn/ui)
- [x] Commit 108cdd6 — exists (Task 2: three-column shell layout)
- [x] pnpm type-check: clean (0 errors)
- [x] pnpm build: 381ms, ✓ built successfully
