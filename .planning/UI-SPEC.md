---
title: Helios Studio — UI Specification
version: v1.0
status: DRAFT
design_source: .planning/UI-design.pen
implementation_stack: shadcn/ui + Tailwind CSS + CSS custom properties (ground truth)
last_updated: 2026-04-29
---

# Helios Studio — UI Specification (v1.0)

> **Design Source**: `.planning/UI-design.pen` is canonical for visual decisions (tokens, layout, component states, motion). This document is canonical for engineering contracts (props, events, a11y, framework choice). When they conflict, see §8 Reconciliation.

## Table of Contents

- [1. Source & Scope](#1-source--scope)
- [2. Design Tokens](#2-design-tokens)
  - [2.1 Color tokens](#21-color-tokens-light--dark-17-colors)
  - [2.2 Typography tokens](#22-typography-tokens)
  - [2.3 Spacing & radius](#23-spacing--radius)
  - [2.4 Shadow & blur tokens](#24-shadow--blur-tokens)
- [3. Motion Ladder](#3-motion-ladder)
- [4. Type & Spacing Scales](#4-type--spacing-scales)
- [5. Accessibility Contract](#5-accessibility-contract)
  - [5.1 WCAG 2.2 AA gates](#51-wcag-22-aa-gates-enforced-on-every-shipped-component)
  - [5.2 AAA aspirational on chat surface](#52-aaa-aspirational-on-chat-surface-dark-mode-only)
  - [5.3 Contrast audit results](#53-contrast-audit-results)
  - [5.4 Keyboard model](#54-keyboard-model-cmd-k-tab-order-focus-trap-escape-behavior)
  - [5.5 Screen reader contract](#55-screen-reader-contract-aria-live-regions-announcements)
  - [5.6 Reduced motion / forced colors / high contrast](#56-reduced-motion--forced-colors--high-contrast)
- [6. Component Matrix](#6-component-matrix)
  - [6.1 CL-1 Button](#61-cl-1-button) · [6.2 CL-2 MessageBubble](#62-cl-2-messagebubble) · [6.3 CL-3 Composer](#63-cl-3-composer) · [6.4 CL-4 PhaseGroup](#64-cl-4-phasegroup) · [6.5 CL-5 Status & Subagent pills](#65-cl-5-status--subagent-pills) · [6.6 CL-6 ArtifactTab + Toggle](#66-cl-6-artifacttab--toggle) · [6.7 CL-7 MemoryChip + CitationChip](#67-cl-7-memorychip--citationchip) · [6.8 CL-8 Iconography](#68-cl-8-iconography)
  - [6.9 Cmd-K palette](#69-composite-cmd-k-palette-wf-05) · [6.10 SlashMenu](#610-composite-slashmenu-wf-03) · [6.11 MentionPicker](#611-composite-mentionpicker-wf-04) · [6.12 BranchTree](#612-composite-branchtree-wf-07) · [6.13 ArtifactTabStrip](#613-composite-artifacttabstrip-wf-08) · [6.14 VersionTimeline](#614-composite-versiontimeline-wf-11) · [6.15 ArtifactGallery](#615-composite-artifactgallery-wf-12) · [6.16 SettingsHome](#616-composite-settingshome-wf-30) · [6.17 ProviderGrid](#617-composite-providergrid-wf-24) · [6.18 ModelPicker](#618-composite-modelpicker-wf-25) · [6.19 SubagentOverlay](#619-composite-subagentoverlay-ch-3) · [6.20 PermissionModeCycle](#620-composite-permissionmodecycle-wf-22)
- [7. Flow Catalog (WF-01..WF-30)](#7-flow-catalog-wf-01wf-30)
- [8. Reconciliation](#8-reconciliation)
- [9. Appendix — Component Mega-Table](#9-appendix--component-mega-table)
- [10. Open Questions](#10-open-questions)

---

## 1. Source & Scope

**Provenance.**

- **Visual ground truth.** `.planning/UI-design.pen` (2.9 MB, 72 top-level frames, 29 design tokens, themes `{mode: [dark, light]}`). The `.pen` is read-only from this spec's perspective — visual decisions originate there.
- **Behavioral ground truth.** `.planning/Helios_blueprint_v1.0_unified.md` §15 (UI Architecture). Studio runtime invariants, IPC envelope shape, Tauri Channel<T> projection from `EngineEvent` → `StudioEvent`.
- **Vocabulary.** `.planning/CONTEXT.md` is the lexicon for every term used here. When this spec writes `Conversation`, `Session`, `Scratchpad`, `EngineEvent`, `StudioEvent`, `Artifact`, `Skill`, `Subagent`, `Slash command`, `Hook`, `VersionRef`, `HLC`, it means exactly what CONTEXT.md says.
- **Roadmap binding.** `.planning/ROADMAP.md` phases 2 / 3 / 7 / 9 / 10 / 11 / 12 / 13 / 14 / 17 cite this spec as their UI source-of-truth.
- **ADRs.** ADR-0001 (embedded engine, no sidecar), ADR-0003 (ConversationId supra-Session) shape navigation/branch UX in §6.12 BranchTree and §7.7 WF-07.

**Locked decisions.**

| # | Decision | Rationale |
|---|---|---|
| 1 | Output: `.planning/UI-SPEC.md` only | Blueprint §15 already updated in prior pass; do not duplicate behavior here |
| 2 | Diagram dialects: `stateDiagram-v2` for branching, `flowchart LR` for linear, `sequenceDiagram` for engine↔UI traces | Keeps Mermaid minimal and grep-able |
| 3 | Depth: tokens + per-component matrix + Mermaid per WF | Engineering contract grade |
| 4 | Scope: all 30 WF in v1.0; 5 carry `[v1.1-elastic]` flag with one-line note | Honest expectation-setting |
| 5 | Matrix shape: per-component subsection (anatomy + props + states + events + a11y + tokens) **plus** appendix mega-table | Local detail + global scan |
| 6 | Tokens: BOTH `--helios-*` CSS custom properties AND Tailwind `theme.extend.colors.*` aliases | Tailwind reads vars, vars are SSOT |
| 7 | Conflict rule: `.pen` wins **visual**, blueprint wins **behavioral** | Clear adjudication |
| 8 | Accessibility: WCAG 2.2 AA enforced, AAA aspirational on chat (dark mode only) | Aligned with §5.3 contrast audit |
| 9 | Motion: 4-rung ladder + 1 hero rung, `prefers-reduced-motion` honored | Single dialect across primitives |
| 10 | Visuals in spec: frame-ID refs + ASCII anatomy. PNG export deferred (§10) | Avoid binary churn in PRs |

**v1.0 vs `[v1.1-elastic]`.**

| Flow | Status | Reason |
|---|---|---|
| WF-19 Bi-temporal time-travel | `[v1.1-elastic]` | Read-only as-of replay ships v1.0; resume-from-as-of fork deferred (Lunaris API maturity) |
| WF-23 Checkpoint rewind | `[v1.1-elastic]` | Read-only listing ships v1.0; destructive rewind UX deferred |
| WF-27 Share read-only URL | `[v1.1-elastic]` | Local viewer ships v1.0; cloud-hosted reader deferred |
| WF-28 Mobile (<768) Vaul sheet | `[v1.1-elastic]` | Desktop-first in v1.0; mobile redesign deferred |
| WF-29 Tauri tray HUD | `[v1.1-elastic]` | Tray icon ships v1.0; HUD popover deferred |

**Downstream consumers.**

| Phase | Reads § |
|---|---|
| Phase 2 (Tauri shell + IPC) | §1, §6.4 PhaseGroup, §7.21 WF-21 |
| Phase 3 (Settings cascade UI) | §6.16 SettingsHome, §6.17 ProviderGrid, §6.18 ModelPicker, §7.18, §7.24, §7.25, §7.30 |
| Phase 7 (Chat surface MVP) | §2 tokens, §3 motion, §5 a11y, §6.1–6.8 components, §7.2 |
| Phase 9 (Memory chips & history) | §6.7, §6.14, §7.16, §7.17, §7.18, §7.19 |
| Phase 10 (Artifact pane) | §6.6, §6.13, §6.14, §6.15, §7.8–7.13 |
| Phase 11 (Subagent UX) | §6.19, §7.21 |
| Phase 12 (BYOK + provider mgmt) | §6.17, §6.18, §7.24, §7.25 |
| Phase 13 (MCP integrations) | §7.26 |
| Phase 14 (Skills / Slash / Mention) | §6.10, §6.11, §7.3, §7.4 |
| Phase 17 (Polish + a11y audit) | §5 in full, §8 reconciliation |

**Vocabulary alignment.** This spec uses `Conversation` (the user-facing chat thread, lineage of `Session`s sharing a `ConversationId` and a single `Scratchpad`), `Session` (one runtime execution of `helios-core::Session<S>`), `EngineEvent` (typed bus message), `StudioEvent` (frontend-shaped projection over Tauri `Channel<T>`), `Artifact` (Helios-managed MVCC content unit, one of nine kinds), `Skill` / `Subagent` / `Slash command` / `Hook` per CONTEXT.md. Bare "event", "thread", "chat", "run", "notebook" are forbidden.

---

## 2. Design Tokens

### 2.1 Color tokens (light + dark, 17 colors)

**Token table** — 17 colors × 2 modes. All values are sourced from `.planning/UI-design.pen` (29 tokens, themed `{mode: [dark, light]}`). Hex literals appear here once as documentation; engineering code reads `var(--helios-*)` only.

| Token | Dark | Light | Role |
|---|---|---|---|
| `accent` | `#E8833A` | `#C06020` | Primary action, focus ring, active tab underline |
| `accent-fg` | `#FFFFFF` | `#FFFFFF` | Foreground that paints on `accent` |
| `accent-weak` | `#E8833A33` | `#C0602033` | Tinted fills (selected list rows, chip backgrounds) |
| `agent-blue` | `#7AB3E8` | `#3A78C0` | Executor / Subagent (analyst class) |
| `agent-purple` | `#A88AE0` | `#7A5CC0` | Planner / memory chip / incognito stripe |
| `bg-deep` | `#0F0E0D` | `#FAF8F4` | App canvas |
| `bg-panel` | `#1A1816` | `#FFFFFF` | Sidebar, settings pane, popover surface |
| `bg-raised` | `#24211E` | `#F2EEE7` | Card, message bubble (assistant), tab body |
| `bg-hover` | `#2A2724` | `#EDE8DF` | Pointer-hover surface tint |
| `border-subtle` | `#2A2724` | `#E5E0D6` | Hairline within a panel |
| `border-strong` | `#3A3633` | `#C9C2B4` | Cross-panel division, focus halo base |
| `fg-primary` | `#F5F1EB` | `#1A1816` | Body & headings |
| `fg-secondary` | `#A8A29A` | `#5A554E` | Captions, metadata, secondary labels |
| `fg-tertiary` | `#6E6963` | `#8C8780` | Decoration / large text only — fails AA (see §5.3) |
| `success` | `#5FB580` | `#3F8A5C` | Verify-pass, configured provider |
| `warning` | `#E0B050` | `#A8761A` | Yolo mode, expiring trial, dirty unsaved |
| `error` | `#D96565` | `#B23838` | Verify-fail, BYOK auth fail, destructive |

**CSS custom properties** — single source of truth; light is the default, `[data-theme="dark"]` overrides.

```css
:root {
  --helios-accent: #C06020;
  --helios-accent-fg: #FFFFFF;
  --helios-accent-weak: #C0602033;
  --helios-agent-blue: #3A78C0;
  --helios-agent-purple: #7A5CC0;
  --helios-bg-deep: #FAF8F4;
  --helios-bg-panel: #FFFFFF;
  --helios-bg-raised: #F2EEE7;
  --helios-bg-hover: #EDE8DF;
  --helios-border-subtle: #E5E0D6;
  --helios-border-strong: #C9C2B4;
  --helios-fg-primary: #1A1816;
  --helios-fg-secondary: #5A554E;
  --helios-fg-tertiary: #8C8780;
  --helios-success: #3F8A5C;
  --helios-warning: #A8761A;
  --helios-error: #B23838;
}

[data-theme="dark"] {
  --helios-accent: #E8833A;
  --helios-accent-fg: #FFFFFF;
  --helios-accent-weak: #E8833A33;
  --helios-agent-blue: #7AB3E8;
  --helios-agent-purple: #A88AE0;
  --helios-bg-deep: #0F0E0D;
  --helios-bg-panel: #1A1816;
  --helios-bg-raised: #24211E;
  --helios-bg-hover: #2A2724;
  --helios-border-subtle: #2A2724;
  --helios-border-strong: #3A3633;
  --helios-fg-primary: #F5F1EB;
  --helios-fg-secondary: #A8A29A;
  --helios-fg-tertiary: #6E6963;
  --helios-success: #5FB580;
  --helios-warning: #E0B050;
  --helios-error: #D96565;
}
```

**Tailwind alias layer** — every Tailwind utility resolves through CSS vars so theme switching is a one-attribute flip with no JS reflow.

```ts
// tailwind.config.ts (extract)
import type { Config } from "tailwindcss";

export default {
  theme: {
    extend: {
      colors: {
        accent: {
          DEFAULT: "var(--helios-accent)",
          fg: "var(--helios-accent-fg)",
          weak: "var(--helios-accent-weak)",
        },
        agent: {
          blue: "var(--helios-agent-blue)",
          purple: "var(--helios-agent-purple)",
        },
        bg: {
          deep: "var(--helios-bg-deep)",
          panel: "var(--helios-bg-panel)",
          raised: "var(--helios-bg-raised)",
          hover: "var(--helios-bg-hover)",
        },
        border: {
          subtle: "var(--helios-border-subtle)",
          strong: "var(--helios-border-strong)",
        },
        fg: {
          primary: "var(--helios-fg-primary)",
          secondary: "var(--helios-fg-secondary)",
          tertiary: "var(--helios-fg-tertiary)",
        },
        success: "var(--helios-success)",
        warning: "var(--helios-warning)",
        error: "var(--helios-error)",
      },
    },
  },
} satisfies Config;
```

**Usage rules** (enforced by ESLint + design review):

- **Never raw hex** in component code — only `var(--helios-*)` or Tailwind alias. The hex table above is documentation, not API.
- **Never `--helios-fg-tertiary` for body or label text** — AA fails in both modes (§5.3). Allowed for ≥18pt large text and non-text decoration only.
- **Never paint accent-colored text on `bg-deep` light** (4.01:1, fails AA) — use `bg-accent` + `text-accent-fg` instead.
- **Never paint `agent-blue` text on `bg-deep` light** (4.28:1, fails AA) — use the chip pattern (`bg-accent-weak` + `text-fg-primary`).
- **Borders cross panels with `border-strong`, divide within with `border-subtle`** — no exceptions; strong-on-strong creates a double-line artifact at panel joins.
- **Theme switching is a `data-theme` attribute on `<html>`** — components must not branch on theme in JS; CSS variables resolve everything.

### 2.2 Typography tokens

**Font families.**

```css
:root {
  --helios-font-sans: "Geist", ui-sans-serif, system-ui, -apple-system, sans-serif;
  --helios-font-serif: "Fraunces", ui-serif, Georgia, serif;
  --helios-font-mono: "Geist Mono", ui-monospace, "SFMono-Regular", Menlo, monospace;
}
```

**Sans scale (Geist) — body, controls, navigation.**

| Step | Size | Line-height | Use |
|---|---|---|---|
| `text-xs` | 12 px | 1.4 (16.8) | Cost pill, frame ID, mono-paired captions |
| `text-sm` | 13 px | 1.45 (18.85) | Metadata, citation timestamps |
| `text-base` | 14 px | 1.5 (21) | Default body, button label |
| `text-md` | 16 px | 1.5 (24) | MessageBubble body, Composer input |
| `text-lg` | 20 px | 1.4 (28) | Section headers, ArtifactTab title |
| `text-xl` | 24 px | 1.35 (32) | Page-level headers, settings tab labels |
| `text-2xl` | 30 px | 1.25 (37.5) | Empty-state subhead, dialog titles |
| `text-3xl` | 36 px | 1.2 (43.2) | Rare; modal hero only |

**Serif display (Fraunces) — hero & section labels only.**

| Step | Size | Line-height | Use |
|---|---|---|---|
| `display-sm` | 28 px | 1.15 (32.2) | Empty-state CTA hero subline |
| `display-md` | 40 px | 1.1 (44) | First-launch welcome hero |
| `display-lg` | 56 px | 1.05 (58.8) | Marketing-style empty Conversation hero |

Fluid hero scaling: `font-size: clamp(2rem, 1.5rem + 2.5vw, 3.5rem);` (28 → 56 px between 360 px and 1440 px viewports).

**Mono (Geist Mono) — code, tokens, IDs.**

| Step | Size | Line-height | Use |
|---|---|---|---|
| `mono-sm` | 13 px | 1.5 (19.5) | Inline code, frame IDs, model identifiers |
| `mono-md` | 14 px | 1.55 (21.7) | Code blocks, diff body, terminal output |

**Font-feature settings.**

```css
.font-sans  { font-feature-settings: "ss01", "cv11"; }   /* Geist alt-a + tabular metrics */
.font-serif { font-feature-settings: "ss01", "lnum"; }   /* Fraunces opt-soft + lining nums */
.font-mono  { font-feature-settings: "calt" 0, "zero"; } /* no ligatures, slashed zero */
```

**Vertical rhythm.** Every line-height resolves to a multiple of 4 px (the spacing grid in §2.3). Mixed scales on a single surface must align at 8 px multiples to preserve the baseline.

### 2.3 Spacing & radius

**Spacing scale.** 4 px grid; do not invent intermediate values.

| Token | Value | Use |
|---|---|---|
| `--helios-space-1` | 4 px | Icon padding, focus-ring offset |
| `--helios-space-2` | 8 px | Inline gap (icon↔label), badge inner-x |
| `--helios-space-3` | 12 px | Control padding (button px, input py) |
| `--helios-space-4` | 16 px | Card padding, message bubble gutter |
| `--helios-space-5` | 24 px | Section gap, dialog content padding |
| `--helios-space-6` | 32 px | Panel gutter, page-level top margin |

**Radius.**

| Token | Value | Use |
|---|---|---|
| `--helios-radius-sm` | 6 px | Pills, badges, chips |
| `--helios-radius-md` | 10 px | Buttons, inputs, ArtifactTab |
| `--helios-radius-lg` | 12 px | Cards, panels, modals, popovers |
| `--helios-radius-full` | 9999 px | Avatars, dot indicators |

**Max-measure** (max-width on text containers; readability gate).

- Body prose: `66ch`
- Chat MessageBubble: `72ch`
- Code/diff blocks: `90ch`
- Hero / display text: `56ch`

### 2.4 Shadow & blur tokens

**Shadow tokens.**

```css
:root {
  --helios-shadow-sm: 0 1px 0 rgba(0,0,0,0.04), 0 1px 2px rgba(0,0,0,0.04);
  --helios-shadow-md: 0 4px 8px rgba(0,0,0,0.06), 0 2px 4px rgba(0,0,0,0.04);
  --helios-shadow-lg: 0 12px 24px rgba(0,0,0,0.10), 0 4px 8px rgba(0,0,0,0.06);
  --helios-shadow-overlay: 0 24px 48px rgba(0,0,0,0.18), 0 8px 16px rgba(0,0,0,0.10);
  --helios-blur-popover: 8px;
  --helios-blur-palette: 12px;
}

[data-theme="dark"] {
  --helios-shadow-sm: 0 1px 0 rgba(0,0,0,0.30), 0 1px 2px rgba(0,0,0,0.30);
  --helios-shadow-md: 0 4px 8px rgba(0,0,0,0.40), 0 2px 4px rgba(0,0,0,0.30);
  --helios-shadow-lg: 0 12px 24px rgba(0,0,0,0.50), 0 4px 8px rgba(0,0,0,0.40);
  --helios-shadow-overlay: 0 24px 48px rgba(0,0,0,0.65), 0 8px 16px rgba(0,0,0,0.45);
}
```

| Token | Use |
|---|---|
| `shadow-sm` | Hairline lift on `bg-raised` cards, ArtifactTab strip |
| `shadow-md` | Hover/active lift on Cards, ProviderGrid item |
| `shadow-lg` | Floating popovers (SlashMenu, MentionPicker, HoverCard) |
| `shadow-overlay` | Cmd-K palette, Settings modal, confirm dialogs |

**Elevation (z-index map).** No ad-hoc z values.

| Layer | z | Examples |
|---|---|---|
| Surface | 0 | App canvas, panels |
| Sticky | 10 | TitleBar, ArtifactTab strip |
| Popover | 20 | SlashMenu, MentionPicker, HoverCard |
| Modal | 30 | Cmd-K palette, Settings, confirm dialogs |
| Toast | 40 | Memory toast, error banner, SubagentOverlay |

**Border policy.** `border-subtle` divides within a panel (e.g. settings-row separators). `border-strong` divides across panels (e.g. sidebar↔chat hairline). Never combine — strong-on-strong creates a 2 px artifact at panel joins.

---

## 3. Motion Ladder

**Motion ladder.** Five duration rungs, three easings. Single dialect across the app.

| Rung | Duration | Use |
|---|---|---|
| `instant` | 80–120 ms | Hover tint, focus ring, pressed state |
| `quick` | 150–200 ms | Button click, tab activate, dropdown open |
| `standard` | 200–300 ms | PhaseGroup expand, ArtifactTab swap, popover slide |
| `emphasized` | 300–450 ms | Modal open, side-panel slide, SubagentOverlay enter |
| `hero` | 500–650 ms | First-launch welcome, empty-state reveal |

**Easings.**

| Token | `cubic-bezier()` | Use |
|---|---|---|
| `ease-workhorse` | `cubic-bezier(0.20, 0.00, 0.10, 1.00)` | All rungs by default |
| `ease-hero` | `cubic-bezier(0.16, 1.00, 0.30, 1.00)` | Hero rung; gentle overshoot |
| `ease-resize` | `cubic-bezier(0.40, 0.00, 0.20, 1.00)` | Composer textarea autosize, panel resize |

**CSS custom properties.**

```css
:root {
  --helios-motion-instant: 100ms;
  --helios-motion-quick: 180ms;
  --helios-motion-standard: 240ms;
  --helios-motion-emphasized: 360ms;
  --helios-motion-hero: 560ms;
  --helios-ease-workhorse: cubic-bezier(0.20, 0.00, 0.10, 1.00);
  --helios-ease-hero: cubic-bezier(0.16, 1.00, 0.30, 1.00);
  --helios-ease-resize: cubic-bezier(0.40, 0.00, 0.20, 1.00);
}
```

**Per-component default rung.**

| Component | Rung | Easing |
|---|---|---|
| Button hover/press | instant | workhorse |
| Button click | quick | workhorse |
| Cmd-K palette open | emphasized | workhorse |
| SlashMenu / MentionPicker | quick | workhorse |
| ArtifactTab activate | quick | workhorse |
| PhaseGroup expand/collapse | standard | workhorse |
| MessageBubble append | quick | workhorse |
| Composer textarea autosize | (200 ms) | resize |
| Modal / dialog open | emphasized | workhorse |
| SubagentOverlay slide-in | emphasized | hero |
| Empty-state hero | hero | hero |
| Toast enter / exit | quick | workhorse |

**Reduced-motion contract.**

```css
@media (prefers-reduced-motion: reduce) {
  :root {
    --helios-motion-instant: 0ms;
    --helios-motion-quick: 0ms;
    --helios-motion-standard: 0ms;
    --helios-motion-emphasized: 0ms;
    --helios-motion-hero: 0ms;
  }
  /* All transforms suppressed; cross-fade only via opacity 0↔1. */
}
```

When `prefers-reduced-motion: reduce`: no transforms, no parallax, no scroll-pinned reveals, no spring/overshoot. Components animate via opacity only and may freeze duration to 0 ms (instant swap).

---

## 4. Type & Spacing Scales

**Family-by-surface.**

- **Fraunces (serif)**: landing/empty-state hero, section labels rendered in `dsBadge` style, marketing-style first-launch screens. Never body or controls.
- **Geist (sans)**: every body, control, navigation, label, button, and form element. Default everywhere except the two specified surfaces above and code.
- **Geist Mono (mono)**: code blocks, inline `<code>`, cost pills (`$0.42`), frame IDs (`[w2SC9]`), HLC timestamps, model identifiers, terminal output, diff bodies.

**Max-measure.**

| Surface | Max-width |
|---|---|
| Body prose | 66ch |
| Chat MessageBubble | 72ch |
| Code / diff blocks | 90ch |
| Hero / display | 56ch |

**Line-height stack.**

| Size range | Line-height ratio | Notes |
|---|---|---|
| 12 / 13 px | 1.4 | Captions, mono-paired metadata |
| 14 / 16 px | 1.5 | Body, button label, message bubble |
| 20 / 24 px | 1.4 | Section header, ArtifactTab title |
| 30 / 36 px | 1.25 | Page header, dialog title |
| Serif 28 / 40 / 56 px | 1.1 | Hero only |

**Vertical rhythm rule.** Every margin and padding is a multiple of `--helios-space-2` (8 px). Leading therefore lands on the 8 px baseline grid for all sans steps and at 8 px multiples for serif (40 → 44, 56 → 56).

**Responsive breakpoints / container queries.**

| Breakpoint | Width | Collapse |
|---|---|---|
| `xl` | ≥ 1280 px | Sidebar pinned, ArtifactPane side-by-side |
| `lg` | 1024–1279 px | Sidebar collapsed to rail (icons-only); ArtifactPane side-by-side |
| `md` | 768–1023 px | ArtifactPane stacks below chat; rail remains |
| `sm` | < 768 px | `[v1.1-elastic]` Vaul sheet replaces sidebar (WF-28) |

Container queries: ArtifactGallery uses `@container (min-width: 64rem)` to switch between 1/2/3-column grids independent of viewport — keeps the gallery legible inside a detached window.

---

## 5. Accessibility Contract

### 5.1 WCAG 2.2 AA gates (enforced on every shipped component)

Every shipped component must pass these gates. CI runs `axe-core` on Storybook stories and Playwright pages; failures block release.

- **Contrast — normal text ≥ 4.5:1** on its rendered background (SC 1.4.3). Validated against §5.3 audit.
- **Contrast — large text and non-text ≥ 3:1** (SC 1.4.3 large, 1.4.11 non-text). Icons, focus rings, and ≥18pt text count as large/non-text.
- **Focus indicator — 2 px solid ring** in `var(--helios-accent)` with 2 px offset, never removed (SC 2.4.7); plus an inner 1 px halo on `border-strong` so the ring is visible on accent-colored controls (SC 2.4.11 focus-not-obscured).
- **Touch target ≥ 44×44 px** on coarse pointers (SC 2.5.8 recommended). 24×24 px minimum on fine pointers; we ship the recommended size everywhere.
- **No information by color alone** (SC 1.4.1) — every status uses color + icon + label.
- **Tab order matches DOM order**, which matches reading order. Roving-tabindex (PhaseGroup, BranchTree, ArtifactTabStrip) is the only exception, and Tab still escapes the widget.
- **Esc closes the top-most overlay** and restores focus to its invoker (SC 2.1.2 no-keyboard-trap; SC 3.2.1 on-focus).
- **Form fields have associated labels and inline error messages** announced via `aria-describedby` (SC 3.3.1, 3.3.7 redundant entry, 3.3.8 accessible auth — BYOK never asks the user to retype a key already on record).

### 5.2 AAA aspirational on chat surface (dark-mode only)

**Scope.** AAA (7:1 normal, 4.5:1 large) is aspirational on the chat surface only — `MessageBubble` body, `Composer` placeholder and value, `PhaseGroup` cell labels — and **only in dark mode**.

**Evidence (§5.3 audit).** In dark mode, `fg-primary` on `bg-deep` measures 17.14:1 and `fg-secondary` on `bg-deep` measures 7.62:1 — both clear AAA. `accent` on `bg-deep` dark is 7.11:1 (clears AAA, but accent paints chips, not body text).

**Light mode is capped at AA.** Light-mode `accent` on `bg-deep` is 4.01:1 (fails AAA and AA-large-only) and `agent-blue` on `bg-deep` light is 4.28:1 (fails AAA, body-text-AA fails too). Light-mode chat therefore makes no AAA claim.

**Honest disclaimer.** This is **not** a global AAA claim. `fg-tertiary` fails AA in both modes (3.55:1 dark, 3.36:1 light) and is restricted accordingly (§5.3 enforcement note (a)). Surfaces outside chat (settings, gallery, sidebar) target AA only. Contrast claims by surface: chat dark = AAA aspirational; chat light = AA; everywhere else = AA both modes.

### 5.3 Contrast audit results

| Pair | Ratio | AA | AAA |
|---|---|---|---|
| `fg-primary` on `bg-deep` (dark) | 17.14:1 | ✓ | ✓ |
| `fg-secondary` on `bg-deep` (dark) | 7.62:1 | ✓ | ✓ |
| `fg-tertiary` on `bg-deep` (dark) | **3.55:1** | **✗** | ✗ |
| `fg-primary` on `bg-deep` (light) | 16.69:1 | ✓ | ✓ |
| `fg-secondary` on `bg-deep` (light) | 6.96:1 | ✓ | ✗ |
| `fg-tertiary` on `bg-deep` (light) | **3.36:1** | **✗** | ✗ |
| `accent` on `bg-deep` (dark) | 7.11:1 | ✓ | ✓ |
| `accent` on `bg-deep` (light) | **4.01:1** | **✗** | ✗ |
| `agent-blue` on `bg-deep` (light) | **4.28:1** | **✗** | ✗ |
| `error` on `bg-deep` (dark) | 5.51:1 | ✓ | ✗ |

**Enforcement notes.**

- (a) `fg-tertiary` is **restricted to ≥18 pt large text or non-text decoration only** — never body or label text. Linter rule: `--helios-fg-tertiary` may only appear inside selectors that also set `font-size ≥ 18pt` or are inside an SVG/border declaration.
- (b) `accent` and `agent-blue` are **forbidden as light-mode body text**. Components needing accent emphasis paint `bg-accent` + `text-accent-fg` (chip pattern), or use the dark-mode-only path.
- (c) `error` on `bg-deep` dark (5.51:1) passes AA but fails AAA — **error toasts use bold weight + icon redundancy** (`<AlertTriangle>` + label) so the message survives without color discrimination.

### 5.4 Keyboard model (Cmd-K, Tab order, focus trap, escape behavior)

**Shortcut table.**

| Keys | Action |
|---|---|
| Cmd/Ctrl-K | Open Cmd-K palette (WF-05) |
| Cmd/Ctrl-Enter | Submit Composer prompt |
| Cmd/Ctrl-/ | Open SlashMenu (WF-03) at caret |
| `@` | Open MentionPicker (WF-04) at caret |
| Cmd/Ctrl-B | Toggle sidebar pin |
| Cmd/Ctrl-Shift-A | Toggle ArtifactPane visibility |
| Cmd/Ctrl-J | Scroll chat to bottom (latest) |
| Esc | Close top-most overlay; restore focus to invoker |
| `[` / `]` | Cycle PhaseGroup focus left/right |
| Cmd/Ctrl-W | Close active ArtifactTab |
| Cmd/Ctrl-Shift-←/→ | Reorder active ArtifactTab |

**Tab-order rules.** DOM order = reading order. Composer **never traps** focus — Tab inside the textarea inserts a tab character only when no autocomplete is open; otherwise it cycles autocomplete suggestions. Cmd-K palette **traps** focus while open; Esc closes and returns focus to the invoker recorded at open time.

**Roving-tabindex.** PhaseGroup ribbon, BranchTree, and ArtifactTabStrip use roving-tabindex (one tab stop, arrow keys move within, Tab escapes the widget). The active descendant is mirrored to `aria-activedescendant` on the container.

**Focus-restore contract.** Every dialog/overlay records `document.activeElement` at open time and restores it on close — even if the user dismissed via backdrop click rather than Esc. If the invoker has been removed (e.g. message edited away), focus falls back to the nearest landmark (`<main>`).

### 5.5 Screen reader contract (ARIA, live regions, announcements)

**Live-region map.**

| Surface | `aria-live` | `aria-atomic` | Debounce | Notes |
|---|---|---|---|---|
| Chat token stream | `polite` | `false` | 200 ms | Coalesces `TokenChunk` StudioEvents; announces sentence-ish boundaries, not per-token |
| PhaseGroup ribbon | `polite` | `true` | n/a | Single-line announce: "Plan started", "Verify passed (3 checks)", "Reflect failed" |
| Tool-card outcome | `assertive` | `true` | n/a | **Errors only**; success goes to polite chat region |
| Subagent overlay | `polite` | `true` | n/a | Spawn / finish / cancel-acknowledged each emit one announcement |
| Memory toast (WF-17) | `polite` | `true` | n/a | "Memory saved. Undo within 8 seconds." |
| BYOK ping result | `polite` | `true` | n/a | "Anthropic key verified" / "Anthropic key failed: 401" |

**Role assignments.**

| Component | Role | Notes |
|---|---|---|
| MessageBubble | `article` | `aria-labelledby` → header (role + timestamp) |
| PhaseGroup container | `region` | `aria-label="Loop phases"` |
| PhaseGroup cell | `button` | inside roving-tabindex group |
| ArtifactTab | `tab` | inside `tablist`, paired with `tabpanel` |
| Composer textarea | `textbox` | `aria-multiline="true"`, `aria-autocomplete="list"` while menu open |
| Cmd-K palette | `dialog` | modal, `aria-label="Command palette"` |
| BranchTree | `tree` | rows are `treeitem`, `aria-expanded` on fork nodes |
| MemoryChip / CitationChip | `button` | `aria-haspopup="dialog"`, `aria-expanded` mirrors HoverCard state |

**Describedby chains.** Citations and memory chips set `aria-describedby` to the HoverCard content `id` while the popover is open, so screen readers can navigate from chip → recipe summary → episode preview without losing context. The chain is removed on close to avoid stale descriptions.

### 5.6 Reduced motion / forced colors / high contrast

**`prefers-reduced-motion: reduce`** — all rungs collapse to 0 ms (§3 contract), transforms are suppressed, parallax and scroll-pinned reveals disabled. Components use opacity-only crossfade. Spring-based motion (SubagentOverlay, hero) becomes an instant swap.

**`forced-colors: active`** (Windows High Contrast) — all custom colors are dropped in favor of system tokens: `Canvas` for surfaces, `CanvasText` for fg, `LinkText` for accent, `Highlight` for selection, `ButtonFace`/`ButtonText` for controls. All shadows are removed; every border becomes `1px solid CanvasText`. Focus ring uses `Highlight`.

**`prefers-contrast: more`** — `fg-secondary` is promoted to `fg-primary` for body and label text; `border-subtle` is promoted to `border-strong`; `accent-weak` fills are removed (replaced by 1 px `accent` outline so the chip silhouette survives).

**Test fixtures.** Each preference has a matching Storybook decorator (`withForcedColors`, `withReducedMotion`, `withMoreContrast`) and a Playwright `emulateMedia()` test. CI runs the matrix `{ light, dark } × { default, reduce, more, forced-colors }` on a representative page set (chat, settings, gallery).

---

## 6. Component Matrix

### 6.1 CL-1 Button

**Source**: `[w2SC9]`. **Primitive**: shadcn `<Button>` + CVA. **Used in**: every WF (Composer submit/stop, Cmd-K row actions, Settings save, ProviderGrid configure).

**Anatomy**:

```
┌────────────────────────────────────┐
│ [icon?] label [badge?] [chevron?]  │
└────────────────────────────────────┘
```

**Props**:

| name | type | default | notes |
|---|---|---|---|
| `variant` | `"primary" \| "secondary" \| "ghost" \| "destructive" \| "outline" \| "link"` | `"secondary"` | CVA variants |
| `size` | `"sm" \| "md" \| "lg" \| "icon"` | `"md"` | sm 32 / md 36 / lg 44; icon = square |
| `asChild` | `boolean` | `false` | Radix Slot pattern |
| `isLoading` | `boolean` | `false` | Replaces leftIcon with spinner; `aria-busy=true` |
| `leftIcon` / `rightIcon` | `ReactNode` | — | lucide-react node |
| `disabled` | `boolean` | `false` | also `aria-disabled` |

**States**: default → hover → active → pressed → disabled → loading.

**Events**: `onClick(e) → optional StudioEvent::ActionDispatch`. Server actions wrap with `useActionState`.

**A11y**: `role=button`, `focus-visible` 2 px ring on `--helios-accent` with 2 px offset, `aria-busy` while loading, ≥ 44 × 44 px on coarse pointer (size `md`+ already meets; size `sm` adds invisible padding via `min-w-[44px]` on touch).

**Tokens**: primary = `bg-accent` + `text-accent-fg`; secondary = `bg-raised` + `text-fg-primary`; ghost = transparent + `hover:bg-bg-hover`; destructive = `bg-error` + `text-accent-fg`. Radius `--helios-radius-md`. Motion quick rung (180 ms workhorse).

### 6.2 CL-2 MessageBubble

**Source**: `[sw12S]`. **Primitive**: bespoke on Radix `ScrollArea` (parent) + Radix `HoverCard` (actions). **Used in**: WF-02, WF-07, WF-09, WF-16, WF-21.

**Anatomy**:

```
┌────────────────────────────────────────────┐
│ [avatar?] role · timestamp · model         │
│                                            │
│  markdown body (prose, max 72ch)           │
│  ┌──────────────────────────────────┐      │
│  │ [tool-card?]                     │      │
│  └──────────────────────────────────┘      │
│  [citation-chip] [memory-chip] …           │
│              ↳ hover ↦ [copy][branch][cite]│
└────────────────────────────────────────────┘
```

**Props**:

| name | type | default | notes |
|---|---|---|---|
| `message` | `ChatMessage` | — | from `StudioEvent::MessageAppend` |
| `role` | `"user" \| "assistant" \| "system" \| "tool" \| "error"` | — | drives variant |
| `streaming` | `boolean` | `false` | enables polite live region |
| `citations` | `CitationRef[]` | `[]` | renders chip row |
| `onAction` | `(kind, msgId) => void` | — | maps to MessageInteract |

**States**: streaming / finalized / edited / citation-expanded / incognito.

**Events**: `onCopy` / `onCite` / `onBranch` / `onFork` → `StudioEvent::MessageInteract { kind, message_id }`.

**A11y**: `role=article`, `aria-labelledby` → header. While `streaming=true`, container is `aria-live=polite` `aria-atomic=false` with 200 ms debounce; once finalized, live region is detached so re-rendering does not re-announce.

**Tokens**: assistant = `bg-panel`; user = `bg-raised` + 2 px `accent-weak` left strip; system = `bg-deep` + dashed `border-subtle`; tool = `bg-raised` with mono header; error = 1 px `error` border + `bg-error/8%` tint; incognito = `agent-purple` left strip + `agent-purple/8%` background. Code blocks force `font-mono`. Motion quick 180 ms on append, instant on hover-actions reveal.

### 6.3 CL-3 Composer

**Source**: `[PBOx8]`. **Primitive**: bespoke (autosizing `<textarea>` + Radix `<Tooltip>` + Radix `<Popover>` for SlashMenu/MentionPicker). **Used in**: every Conversation surface; mounted in Shell.

**Anatomy**:

```
┌──────────────────────────────────────────────────────────┐
│ [attach] [textarea — autosize 1..12 lines, max-72ch]     │
│ [/]  [@]                              [model][⌘↵ Submit] │
└──────────────────────────────────────────────────────────┘
```

**Props**:

| name | type | default | notes |
|---|---|---|---|
| `value` | `string` | — | controlled |
| `onChange` | `(v) => void` | — | — |
| `onSubmit` | `(payload) => void` | — | maps to `PromptSubmit` |
| `permissionMode` | `"ask" \| "edit" \| "agent" \| "yolo"` | from Session | shows lock icon |
| `modelId` | `string \| TwoTierRef` | from Settings | renders model pill |
| `disabled` | `boolean` | `false` | true while engine `Streaming` (becomes Stop) |

**States**: idle → typing → slash-open → mention-open → submitting → streaming-cancel-armed.

**Events**: `onSubmit` → `StudioEvent::PromptSubmit { text, attachments }`; `onSlashOpen` → opens WF-03; `onMentionOpen` → opens WF-04; `onCancel` → cooperative cancel token (WF-21).

**A11y**: `role=textbox`, `aria-multiline=true`. Placeholder rotates between ProjectKnowledge suggestion chips on focus-loss; `aria-label` is stable ("Message Helios"). Tab does not trap — Tab from textarea moves focus to slash trigger; Shift-Tab returns to attach.

**Tokens**: container `bg-panel` + 1 px `border-subtle`, focus-within ring → 1 px `accent` border + 2 px `accent-weak` halo. Submit button uses primary; Stop replaces it with `bg-warning` + `<Square>` icon. Motion: textarea row growth uses resize-easing at 200 ms.

### 6.4 CL-4 PhaseGroup

**Source**: `[ZODsL]`. **Primitive**: bespoke. **Used in**: every assistant turn; surfaces above the message body.

**Anatomy**:

```
┌──────────┬──────────┬──────────┬───────────┐
│ ⚙ Plan   │ ▷ Act    │ ✓ Verify │ ↻ Reflect │
│ 0.4s ✓   │ 12.1s …  │ pending  │ pending   │
└──────────┴──────────┴──────────┴───────────┘
```

**Props**:

| name | type | default | notes |
|---|---|---|---|
| `phases` | `PhaseSnapshot[]` | — | length 4, ordered Plan→Reflect |
| `variant` | `"compact" \| "expanded"` | `"compact"` | expanded reveals VersionTimeline preview |
| `onPhaseClick` | `(phase) => void` | — | focuses phase artifact |
| `onArtifactDrill` | `(artifactId) => void` | — | opens VersionTimeline (WF-11) |

**States** (per cell): pending / active / passed / failed / skipped.

**Events**: `onPhaseClick` → `StudioEvent::PhaseFocus { phase }`; `onArtifactDrill` → opens VersionTimeline pinned to phase output.

**A11y**: container `role=region` `aria-label="Loop phases"`. Cells use roving-tabindex; `[` / `]` cycles; Enter on a cell triggers `onPhaseClick`. Active cell sets `aria-current="step"`.

**Tokens**: active cell gets 2 px top `accent` strip; outcome borders — `success` on passed, `error` on failed, `border-subtle` on skipped. Cell label uses `text-sm`; duration uses `font-mono text-xs`. Motion: phase-transition standard 250 ms slide-fade between states; reduced-motion → opacity-only crossfade.

### 6.5 CL-5 Status & Subagent pills

**Source**: `[WAOir]`. **Primitive**: shadcn `<Badge>` + CVA. **Used in**: PhaseGroup, SubagentOverlay, MessageBubble header, ProviderGrid, ModelPicker.

**Anatomy**:

```
┌──────────────────────┐
│ • icon? label count? │
└──────────────────────┘
```

**Props**:

| name | type | default | notes |
|---|---|---|---|
| `variant` | `"neutral" \| "info" \| "success" \| "warning" \| "error" \| "agent-planner" \| "agent-executor"` | `"neutral"` | agent-planner=`agent-purple`, agent-executor=`agent-blue` |
| `size` | `"sm" \| "md"` | `"sm"` | sm 20 px / md 24 px tall |
| `dot` | `boolean` | `false` | leading dot indicator |
| `icon` | `ReactNode` | — | lucide icon |
| `pulse` | `boolean` | `false` | running animation |
| `count` | `number` | — | trailing tabular number |

**States**: static / pulsing.

**Events**: none (display only); parent owns interaction.

**A11y**: `aria-label="Status: <variant>"`. Color is **always** paired with icon (per §5.1 no-info-by-color-alone). Pulse animation respects `prefers-reduced-motion`.

**Tokens**: agent variants use `bg-accent-weak` + `text-fg-primary` + 1 px `agent-blue|purple` border; success / warning / error variants are solid (`bg-success` + `text-accent-fg`, etc.). Radius `--helios-radius-sm`. Motion: pulse opacity 0.6 ↔ 1.0 at 1.6 s loop while `pulse=true`.

### 6.6 CL-6 ArtifactTab + Toggle

**Source**: `[EouPq]`. **Primitive**: bespoke on Radix `<Tabs>`. **Used in**: ArtifactTabStrip (WF-08), Shell PaneToggle.

**Anatomy** (ArtifactTab):

```
┌────────────────────────────────────────────┐
│ [kind-icon] title…                  • v3 × │
└────────────────────────────────────────────┘
```

**Props (ArtifactTab)**:

| name | type | default | notes |
|---|---|---|---|
| `artifactId` | `ArtifactId` | — | — |
| `kind` | `"md" \| "code" \| "diagram" \| "svg" \| "sheet" \| "slides" \| "pdf" \| "notebook" \| "mermaid"` | — | drives icon |
| `active` | `boolean` | `false` | sets `aria-selected` |
| `dirty` | `boolean` | `false` | shows dot |
| `onSelect` / `onClose` | handlers | — | — |

**Props (PaneToggle)**:

| name | type | default | notes |
|---|---|---|---|
| `value` | `"chat" \| "artifact" \| "split"` | `"split"` | segmented control |
| `onChange` | `(v) => void` | — | — |

**States**: idle → active → dirty → error.

**Events**: `onSelect` → `StudioEvent::ArtifactFocus { artifactId }`; `onClose` → `StudioEvent::ArtifactClose`.

**A11y**: ArtifactTab `role=tab` + `aria-selected`; tablist uses roving-tabindex; Home/End jump to ends. PaneToggle is a segmented control with `role=group` and three `<button>`s using `aria-pressed`.

**Tokens**: inactive tab `border-subtle` bottom hairline; active tab gets 2 px `accent` underline (replacing the hairline so layout doesn't shift); error border = 1 px `error`. Dirty dot uses `bg-warning`. Radius `--helios-radius-md` top-corners only. Motion: underline slide quick 180 ms workhorse on activate; tab close fade quick 150 ms.

### 6.7 CL-7 MemoryChip + CitationChip

**Source**: `[iZobC]`. **Primitive**: shadcn `<Badge>` + Radix `<HoverCard>`. **Used in**: MessageBubble citation row (WF-16), MentionPicker memory rows (WF-04), VersionTimeline entries (WF-11).

**MemoryChip variants** (one per v1.0 Recipe): `scratchpad` / `episodic` / `digest` / `artifact-history` / `project-knowledge`.
**CitationChip variants**: `memory` / `file` / `url` / `artifact`.

**Anatomy** (chip + popover):

```
chip: [icon] label  · 14:02 (HLC)

hover/focus opens HoverCard:
┌──────────────────────────────────────┐
│ Recipe: Episodic                     │
│ As of: 2026-04-29T14:02:11Z (HLC …)  │
│ ────────────────────────────────     │
│ episode preview, 8 lines max …       │
│ ────────────────────────────────     │
│ [Open in time-travel]   [Pin]        │
└──────────────────────────────────────┘
```

**Props**:

| name | type | default | notes |
|---|---|---|---|
| `recipeKind` | one of 5 | — | maps to icon/color |
| `episodeId` | `EpisodeId` | — | — |
| `asOfHlc` | `HLC` | — | rendered in popover |
| `preview` | `string` | — | 8-line truncate |
| `onOpen` / `onTimeTravel` | handlers | — | — |

**Events**: `onOpen` → `StudioEvent::MemoryDrill { episodeId }`; `onTimeTravel` → opens WF-19 with the chip's HLC pre-selected.

**A11y**: `role=button`, `aria-haspopup="dialog"`, `aria-expanded` mirrors HoverCard state. While open, chip sets `aria-describedby` → popover content `id` (chain detached on close).

**Tokens**: chip background `accent-weak`; MemoryChip uses 1 px `agent-purple` border; CitationChip uses 1 px `agent-blue` border. Icon color = currentColor matching the border. Radius `--helios-radius-sm`. Motion: HoverCard open quick 150 ms slide-up 4 px + fade.

### 6.8 CL-8 Iconography

**Source**: `[CZMqZ]`. **Primitive**: `lucide-react`. **Used in**: every component.

**Size scale** (tied to `--helios-space`): 14 / 16 / 20 / 24 px. No 18 / 22 / 28 / etc. Stroke width `1.75` default; `2.0` on emphasis (active tab, primary button).

**Allowed-icon whitelist** (engineering enforces via type union):

```
folder, folder-open, plus, search, file-text, code, git-branch,
activity, square, x, chevrons-up-down, sparkles, history, settings,
terminal, cog, user, bot, brain, layers, eye, eye-off, lock, unlock,
shield, alert-triangle, check, info, copy, share, trash, edit,
play, pause, stop
```

Adding a new icon requires a design-review entry plus an update to the union type and this whitelist.

**Color rule**: `currentColor` only. **Never** colored fills, **never** SVG-baked palettes. Emphasis is achieved via the parent's `text-*` class (e.g. `text-accent` on active tab icon).

**A11y**:

- Decorative icons: `aria-hidden="true"`, no label.
- Semantic icons (icon-only buttons, status icons): paired with `<span className="sr-only">{label}</span>` and `aria-label` on the parent control.
- Status icons must accompany a label (per §5.1 no-info-by-color-alone). Icon-only status surfaces are forbidden in v1.0.

**Tokens**: color always inherits; size is `width: <Nem>` matching the size scale.

### 6.9 Composite: Cmd-K palette (WF-05)

**Source**: `[cVwPm]`. **Primitive**: shadcn `<Command>` (cmdk) inside Radix `<Dialog>`. **Used in**: WF-05.

**Anatomy**:

```
┌─────────────────────────────────────────┐
│ 🔎 search input                         │
├─────────────────────────────────────────┤
│ Recent                                  │
│   ↳ row · row · row                     │
│ Actions                                 │
│   ↳ row · row                           │
│ Conversations · Artifacts · Skills      │
│   · Settings · Agents                   │
├─────────────────────────────────────────┤
│ ↑↓ navigate   ↵ select   esc close      │
└─────────────────────────────────────────┘
```

**Props**: `open: boolean`, `onOpenChange: (b)=>void`, `initialQuery?: string`.

**Events**: `onSelect(id, kind)` → `StudioEvent::PaletteAction { kind, id }`.

**A11y**: `role="dialog"` + `aria-modal="true"`, focus trap, Esc closes and returns focus to invoker. Result list is a virtual `listbox`; arrow keys + Enter; highlighted row mirrored to `aria-activedescendant`.

**Tokens**: `bg-panel` + `shadow-overlay` + 12 px `backdrop-blur` + `--helios-radius-lg`. Selected row uses `bg-accent-weak`. Motion: open emphasized 250 ms scale 0.98 → 1 + opacity 0 → 1 (workhorse).

### 6.10 Composite: SlashMenu (WF-03)

**Source**: `[TWQUy]`. **Primitive**: bespoke on Radix `<Popover>` anchored to Composer caret. **Used in**: WF-03.

**Anatomy**:

```
┌────────────────────────────────────────┐
│ Built-in                               │
│  /plan       (intent)   Run plan-only  │
│  /verify     (artifact) Force verify   │
│ Project                                │
│  /deploy     (env)      Project hook   │
│ User                                   │
│  /summarize  …          User skill     │
└────────────────────────────────────────┘
```

**Props**: `open`, `anchor`, `query`, `onSelect`.

**Events**: `onSelect(command)` → inserts `/<command>` preamble into Composer and closes the popover.

**A11y**: `role=listbox`, `aria-controls` → Composer textarea id; arrow keys move highlight; Enter selects; Esc returns focus to Composer at the caret position.

**Tokens**: `bg-panel` + `shadow-md` + 8 px backdrop-blur + `--helios-radius-md`. Section headers use `text-xs` + `text-fg-secondary`. Motion: open quick 150 ms slide-up 4 px + fade.

### 6.11 Composite: MentionPicker (WF-04)

**Source**: `[t4ZDv]`. **Primitive**: bespoke on Radix `<Popover>` anchored at Composer caret. **Used in**: WF-04.

**Anatomy**:

```
┌────────────────────────────────────────┐
│ Agents       — analyst · 14:02         │
│ Files        — README.md · 13:55       │
│ Artifacts    — chart.tsx (v3) · 12:40  │
│ Conversations — "Pricing model" · 11:02│
│ Memories     — episodic · 10:18        │
└────────────────────────────────────────┘
```

**Props**: `open`, `anchor`, `query`, `onSelect`.

**Events**: `onSelect(target)` → inserts a mention chip into Composer; if `target.kind === "memory"`, the chip renders as a `MemoryChip` (CL-7), otherwise as a plain reference chip.

**A11y**: `role=listbox`, type-ahead filter, arrow keys + Enter; Tab cycles between section groups; Esc cancels and restores caret.

**Tokens**: same surface as SlashMenu but each section header has a 1 px `accent-weak` underline so groups stay visually distinct under fast filtering. Motion: identical to SlashMenu (quick 150 ms slide-up + fade).

### 6.12 Composite: BranchTree (WF-07)

**Source**: `[2eqZZ]`. **Primitive**: bespoke (SVG edges + node rows). **Used in**: WF-07. Maps to `ConversationId` lineage from ADR-0003.

**Anatomy**:

```
● main · 14:02                  ← current Session
│
├─● fork "regression" · 13:48   ← child Session, same Conversation
│ │
│ └─● incognito · 13:55         ← shadow stripe (no Episodes persisted)
│
└─● fork "v2 prompt" · 13:30
```

Each node = one Session; edges = fork relationships drawn as quadratic-bezier curves.

**Props**: `sessions: SessionMeta[]`, `currentSessionId: SessionId`, `onSelect: (id) => void`, `onFork: (parentId) => void`, `variant: "rail" | "pane"`.

**Events**: `onSelect` → `StudioEvent::SessionSwitch { sessionId }`; `onFork` → `StudioEvent::SessionFork { parentSessionId }`. Note: ConversationId stays the same on fork; SessionId changes (ADR-0003).

**A11y**: `role=tree` `aria-label="Conversation lineage"`, rows are `treeitem` with `aria-level`. Up/Down arrows move between visible nodes; Left collapses; Right expands; Enter selects.

**Tokens**: current Session node = `accent` filled circle; historical = `fg-tertiary` outlined; incognito = `agent-purple` filled with diagonal-stripe pattern. Edge stroke `border-strong` 1.5 px. Motion: branch add/remove standard 220 ms — node scales in 0.6 → 1; reduced-motion → opacity-only.

### 6.13 Composite: ArtifactTabStrip (WF-08)

**Source**: `[wTVIh]`. **Primitive**: bespoke composing CL-6 ArtifactTab; `ResizeObserver` for overflow detection. **Used in**: WF-08.

**Anatomy**:

```
┌──────────────────────────────────────────────────────────┐
│ ‹ [tab][tab][tab][active]…[tab]  ›  ⋯ overflow  +        │
└──────────────────────────────────────────────────────────┘
```

**Props**: `tabs: ArtifactTabModel[]`, `activeId`, `onSelect`, `onClose`, `onReorder`.

**States**: no-overflow / overflow-left / overflow-right / both / dragging-reorder.

**Events**: `onSelect/onClose` → as CL-6; `onReorder(from, to)` → `StudioEvent::ArtifactReorder`; overflow chevron opens a popover listing hidden tabs.

**A11y**: `role=tablist` `aria-orientation="horizontal"`. Left/Right arrow cycles tabs; Home/End jump to ends. Cmd-Shift-Left/Right reorders the active tab (announces "moved to position N" via polite live region). Middle-click and Cmd-W close the active tab.

**Tokens**: bottom 1 px `border-subtle` hairline acts as the strip baseline; active tab's 2 px `accent` underline replaces this hairline locally. Overflow chevron `bg-bg-hover` on hover. Motion: scroll-into-view standard 220 ms on activate; tab close quick 150 ms fade-out + width-collapse.

### 6.14 Composite: VersionTimeline (WF-11)

**Source**: `[bkdzx]`. **Primitive**: bespoke (gitoxide commit log). **Used in**: WF-11, WF-19.

**Anatomy**:

```
● HEAD · 14:02 · "fix off-by-one"   ✓ verified
│       ↳ Session: planner-α
○ v3   · 13:48 · "add edge case"    ✗ failed
│       ↳ Session: executor-β
○ v2   · 13:30 · "initial draft"    — skipped
```

**Props**: `artifactId`, `versions: VersionRef[]`, `onCheckout`, `onCompare`, `onCheckpointRestore`.

**States**: idle / comparing (two picked) / checked-out-historical (HEAD≠tip).

**Events**: `onCheckout(versionRef)` → `StudioEvent::ArtifactCheckout`; `onCompare(left, right)` → opens WF-09 sxs diff; `onCheckpointRestore` → `[v1.1-elastic]` no-op in v1.0.

**A11y**: `role=feed` (when streaming new commits), `aria-busy` while engine writes. Vertical arrow keys move highlight; Enter checks out; Shift-Enter adds to comparison set.

**Tokens**: dot — `accent` on HEAD, `success` on passing-verify, `error` on failed-verify, `border-strong` on skipped. Connecting line `border-subtle` 1 px. Motion: preview expand/collapse standard 220 ms; checkout swap emphasized 350 ms (artifact pane crossfade).

### 6.15 Composite: ArtifactGallery (WF-12)

**Source**: `[wRpqS]`. **Primitive**: bespoke grid of shadcn `<Card>`. **Used in**: WF-12 (Project home).

**Anatomy** (each card):

```
┌───────────────────────┐
│  [kind-icon] title    │
│  ┌─────────────────┐  │
│  │ thumbnail       │  │
│  └─────────────────┘  │
│  v3 · 14:02           │
└───────────────────────┘
```

**Props**: `artifacts: ArtifactSummary[]`, `filter: KindFilter[]`, `sort: "recent" | "edited" | "pinned"`, `onOpen`, `onPin`.

**Events**: `onOpen(artifactId)` → `StudioEvent::ArtifactFocus`; `onPin(artifactId)` → pin chip moves to top of strip.

**A11y**: `role=grid` with `aria-rowcount` / `aria-colcount`. Arrow keys do 2-D navigation; Home/End jump to row ends; Page-Up/Down jump rows.

**Tokens**: cards `bg-raised` + 1 px `border-subtle`; hover lifts to `shadow-md` and `border-strong`. Pinned cards get a 2 px `accent` top edge. Filter chip row uses CL-5 Badges. Motion: first paint staggers fade-up at 80 ms × index, capped at 12 (no longer than ~960 ms total even with 100 cards).

### 6.16 Composite: SettingsHome (WF-30)

**Source**: `[KYqLz]`. **Primitive**: shadcn `<Tabs>` (vertical) + shadcn `<Form>` (react-hook-form + zod). **Used in**: WF-30, WF-18, WF-24, WF-25.

**Anatomy**:

```
┌──────────────┬────────────────────────────────┐
│ General      │ Pane content                   │
│ Providers ◀  │  ┌──────────────────────────┐  │
│ Models       │  │ Field [user]            │  │
│ Memory       │  │ Field [project]         │  │
│ Skills       │  │ Field [local]           │  │
│ Hooks        │  └──────────────────────────┘  │
│ Plugins      │                                │
│ Output styles│  [Cancel]            [Save]    │
│ Agents       │                                │
│ Permissions  │                                │
│ About        │                                │
└──────────────┴────────────────────────────────┘
```

**Props**: `activeTab`, `onTabChange`, `onSave`. Each pane has its own zod schema and writes back via `commands::settings_update`.

**States**: clean / dirty / saving / saved / error.

**Events**: `onSave(tab, payload)` → `StudioEvent::SettingsSaved { tab, scope }`.

**A11y**: `role=tablist` `aria-orientation="vertical"`. Tabs map to panels via `aria-controls`. Tab key from rail enters the pane focus order. Each field has visible label + `aria-describedby` for the cascade-source hint.

**Tokens**: left rail `bg-panel`; pane `bg-deep`; active tab gets a 2 px `accent` left strip. Cascade indicator: small icon next to each field — `<User>` user-level, `<Folder>` project-level, `<HardDrive>` local-level, `<Circle>` session-only — colored `fg-secondary`. Motion: tab switch quick 180 ms underline slide; pane content crossfade quick 150 ms.

### 6.17 Composite: ProviderGrid (WF-24)

**Source**: `[uUiJE]`. **Primitive**: shadcn `<Card>` grid (responsive). **Used in**: WF-24.

**Anatomy** (per provider card):

```
┌─────────────────────────────┐
│  [logo]  Anthropic          │
│          ✓ Configured       │
│  ┌───────────────────────┐  │
│  │ 5 models  · ping 142ms│  │
│  └───────────────────────┘  │
│         [Edit]  [Test]      │
└─────────────────────────────┘
```

Layout: 3-col `≥1024 px` / 2-col `768–1023` / 1-col `<768`.

**Props**: `providers: ProviderConfig[]`, `onConfigure`, `onTest`.

**States**: missing-key / verifying / configured / error.

**Events**: `onConfigure(providerId)` → opens BYOK form storing only a keychain reference (never plaintext); `onTest(providerId)` → Provider-ping with retry; success/failure both write a Recall episode.

**A11y**: container `role=region` `aria-label="Providers"`. Tab order traverses the visual grid row-by-row (DOM matches grid). Each card is a region with `aria-labelledby` → provider name.

**Tokens**: card `bg-raised` + 1 px `border-subtle`; configured = 1 px `success` left strip; error = 1 px `error` border + warning icon. Logo color = currentColor (provider-monochrome). Motion: ping result quick 150 ms badge crossfade.

### 6.18 Composite: ModelPicker (WF-25)

**Source**: `[KAxQ4]`. **Primitive**: shadcn `<Select>` with custom row renderer. **Used in**: WF-25, Composer model pill, Settings → Models.

**Anatomy** (each row):

```
[logo] claude-opus-4-7      200k  $15/$75   ~340ms
[logo] claude-haiku-4-5     200k   $1/$5    ~110ms
```

**Modes**: `single` (one Select) or `two-tier` (two stacked Selects: Planner + Executor) per `TwoTierModel<P,E>`.

**Props**: `value`, `onChange`, `role: "planner" | "executor" | "single"`, `availableModels`.

**States**: loading-from-Provider / empty (no providers configured) / error / ready.

**Events**: `onChange(modelId, role)` → `StudioEvent::ModelChanged { role, modelId }`.

**A11y**: trigger `role=combobox` `aria-expanded`; listbox uses arrow keys + Enter. In two-tier mode, the two Selects share an `aria-describedby` linking to a "Two-tier orchestration: Planner directs Plan/Reflect; Executor handles Act" hint.

**Tokens**: active row `bg-accent-weak`; planner chip uses `agent-purple` border; executor chip uses `agent-blue`. Pricing values render `font-mono`. Latency badge color: `success` <200 ms, `warning` 200–500 ms, `error` >500 ms. Motion: dropdown open quick 180 ms slide + fade.

### 6.19 Composite: SubagentOverlay (CH-3)

**Source**: `[tyqB2]`. **Primitive**: bespoke overlay (`position: fixed`, bottom-right). **Used in**: WF-21 long-running flows; surfaces during Subagent dispatch.

**Anatomy**:

```
                                ┌─────────────────────┐
                                │ ◉ analyst-α    Act  │
                                │ 00:42                │
                                │            [Cancel]  │
                                └─────────────────────┘
                                ┌─────────────────────┐
                                │ ◉ scout-β     Plan  │
                                │ 00:08                │
                                │            [Cancel]  │
                                └─────────────────────┘
```

**Props**: `subagents: SubagentSummary[]`, `onFocus`, `onCancel`.

**States** (per card): running / complete / cancelling / failed.

**Events**: `onFocus(subagentId)` → `StudioEvent::SubagentFocus`; `onCancel(subagentId)` → cooperative cancellation token (signals child Session, does not kill).

**A11y**: container `role=region` `aria-label="Active subagents"` `aria-live="polite"` so card append/remove is announced. Each card is a Tab stop with two interior buttons (Focus, Cancel).

**Tokens**: card `bg-raised` + `shadow-lg` + 2 px `agent-purple` left strip. Running phase pill uses CL-5 with `pulse` set. Cancelling fades the pill to `warning`. Motion: slide-in-from-right emphasized 320 ms with hero easing (gentle overshoot); slide-out quick 180 ms; reduced-motion → opacity-only.

### 6.20 Composite: PermissionModeCycle (WF-22)

**Source**: `[uJLRR]`. **Primitive**: bespoke pill in TitleBar. **Used in**: WF-22.

**Anatomy**:

```
┌──────────────────────────┐
│ 🔒 ask  ▾                │
└──────────────────────────┘
```

**Modes** (cycle order):

| Mode | Capability | Token color |
|---|---|---|
| `ask` | Read + Plan only; every tool call prompts | neutral |
| `edit` | Writes scoped to Project root only | `agent-blue` |
| `agent` | Full tool access incl. Bash | `accent` |
| `yolo` | No permission prompts; PreToolUse hook auto-approves | `warning` |

Default: `edit` per blueprint behavioral rule (resolves §8 finding).

**Props**: `mode`, `onChange`.

**Events**: `onChange(mode)` → `StudioEvent::PermissionModeChanged { mode }` → persists as Session-scope override (cascade).

**A11y**: `role=button`, click cycles forward; Shift-click cycles backward; Esc cancels any in-flight permission prompt that the cycle implicitly approves. First entry into `yolo` triggers a confirm dialog with `aria-modal=true`.

**Tokens**: pill background = mode color at 12 % opacity; border = mode color at 100 %; icon swap (`lock` → `unlock` → `unlock` + dot → `alert-triangle`). Motion: quick 150 ms color crossfade on cycle.

---

## 7. Flow Catalog (WF-01..WF-30)

### 7.1 WF-01 First-launch (BYOK / Pro trial)

**Source**: `[SigW6]`. **Trigger**: first launch with no `~/.helios/settings.json`. **Surface**: Welcome modal + BYOK form. **Status**: v1.0.

```mermaid
flowchart LR
  W[Welcome] --> C{BYOK or Pro?}
  C -->|BYOK| K[KeychainStore]
  C -->|Pro trial| T[Pro Token Fetch]
  K --> P[ProviderPing]
  T --> P
  P -->|ok| PR[Project Picker]
  P -->|fail| K
  PR --> S[Empty SessionStart]
```

User picks BYOK or Pro trial; the keychain command (`tauri-plugin-keychain`) stores only a reference, never plaintext. ProviderPing runs with a 4 s timeout and falls back into the form on 401/timeout. Successful ping advances to the Project picker, which initializes a new `SessionId` under a fresh `ConversationId` and emits `EngineEvent::SessionStarted`.

### 7.2 WF-02 Empty state — suggestion chips

**Source**: `[yzeGC]`. **Trigger**: new Conversation with no messages. **Surface**: Chat canvas. **Status**: v1.0.

```mermaid
flowchart LR
  E[Empty Conversation] --> R[Recall ProjectKnowledge]
  R --> CR[Suggestion chip row]
  CR --> CP[Chip Press]
  CP --> PF[Prompt Prefill]
  PF --> SU[PromptSubmit]
```

The chip row blends 3 hot suggestions from the ProjectKnowledge recipe (recent intents in the same Project) with 2 global cold-starts (e.g. "Summarize this codebase"). First chip auto-focuses on mount; left/right arrows cycle. Pressing a chip writes the suggestion text into the Composer (does not auto-submit) and emits `StudioEvent::SuggestionAccepted` for the engine to log as ProjectKnowledge feedback.

### 7.3 WF-03 Slash menu

**Source**: `[TWQUy]`. **Trigger**: leading `/` in Composer. **Surface**: SlashMenu popover. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> SlashOpen: type "/"
  SlashOpen --> Filtering: type chars
  Filtering --> Selected: ↑/↓
  Selected --> Inserted: Enter
  Inserted --> Idle
  SlashOpen --> Idle: Esc
  Filtering --> Idle: Esc
```

Typing `/` at the Composer caret opens the popover anchored to the caret. Type-ahead filters across three command sources (built-in, project, user); arrow keys move highlight; Enter inserts `/<command>` as a Composer preamble and closes the popover. Esc cancels and returns focus to the Composer at the caret position; no event fires.

### 7.4 WF-04 @-mention picker

**Source**: `[t4ZDv]`. **Trigger**: `@` in Composer. **Surface**: MentionPicker popover. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> MentionOpen: type "@"
  MentionOpen --> SectionPick: Tab
  SectionPick --> ResolveTarget: ↑/↓ + Enter
  ResolveTarget --> InsertChip
  InsertChip --> Idle
  MentionOpen --> Idle: Esc
```

`@` opens the picker with sections agents / files / artifacts / conversations / memories resolved asynchronously (MemoryPort for memory + conversations, filesystem for files, registry for agents/artifacts). Tab cycles the active section; arrow keys + Enter resolve the target and insert a typed chip — memories render as `MemoryChip` (CL-7), others as a generic reference chip. Esc cancels and clears the `@` trigger character.

### 7.5 WF-05 Cmd-K palette

**Source**: `[cVwPm]`. **Trigger**: Cmd/Ctrl-K from anywhere. **Surface**: modal palette overlay. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Hidden
  Hidden --> Open: Cmd-K
  Open --> Filtering: type
  Filtering --> ActionDispatch: Enter
  ActionDispatch --> Hidden
  Open --> Hidden: Esc
  Filtering --> Hidden: Esc
```

Cmd-K opens a modal `<Dialog>` containing the cmdk Command. Sections: actions, conversations, artifacts, skills, settings, agents. On open, the previously-focused element is recorded; on close (Esc, backdrop click, or selection), focus returns to the recorded element. Selecting a row emits `StudioEvent::PaletteAction { kind, id }` and the engine dispatches accordingly (open conversation, focus artifact, navigate settings, etc.).

### 7.6 WF-06 Keyboard shortcuts

**Source**: `[CiKz0]`. **Trigger**: `?` press anywhere or Settings → Keyboard. **Surface**: cheatsheet dialog. **Status**: v1.0 (customization `[v1.1-elastic]`).

```mermaid
flowchart LR
  P[Shortcut press] --> M[Surface match]
  M -->|match| A[Action dispatch]
  M -->|no match| N[No-op]
  A --> T[Toast confirm low-pri]
```

Cheatsheet groups shortcuts by taxonomy: Navigation / Editing / Phase / Artifact / Permission / Memory. Customization (rebinding) is deferred to v1.1; v1.0 ships static defaults. Reduced-motion suppresses the dialog entrance transform; toast confirm is low-priority and announces via polite live region only.

### 7.7 WF-07 Branching arrows + tree

**Source**: `[2eqZZ]`. **Trigger**: edit-and-resubmit any user message. **Surface**: chat + BranchTree rail. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Linear
  Linear --> ForkArmed: Edit user msg
  ForkArmed --> Forked: Resubmit
  Forked --> Switch
  Switch --> Linear: pick branch
```

Editing any historical user message arms a fork: the user can resubmit and the engine spawns a new Session with the same `ConversationId` (per ADR-0003) and a fresh `SessionId`. The Scratchpad is shared across the lineage; the new Session's HEAD diverges from the parent at the edited turn. UI re-renders BranchTree on every fork; switching branches calls `StudioEvent::SessionSwitch` and reloads the chat from the picked Session's HEAD.

### 7.8 WF-08 Multi-artifact tab strip + overflow

**Source**: `[wTVIh]`. **Trigger**: ArtifactCreate or open. **Surface**: ArtifactTabStrip. **Status**: v1.0.

```mermaid
flowchart LR
  C[ArtifactCreate] --> A[Tab Append]
  A --> O{Overflow?}
  O -->|no| F[Focus tab]
  O -->|yes| D[Overflow chevron]
  D --> M[Overflow menu]
  M --> S[Select hidden tab]
  S --> F
```

A `ResizeObserver` on the strip recomputes overflow on every tab append, viewport resize, or sidebar toggle; hidden tabs land in the overflow popover. Cmd-Shift-Left/Right reorders the active tab; the change emits `StudioEvent::ArtifactReorder { from, to }` and is announced via polite live region. Close paths: mouse middle-click on a tab, keyboard Cmd-W on the active tab, or × button — all emit `StudioEvent::ArtifactClose`.

### 7.9 WF-09 Side-by-side full diff

**Source**: `[lnBrI]`. **Trigger**: pick two `VersionRef`s in VersionTimeline. **Surface**: full-width Diff pane. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Inline
  Inline --> Compare: pick L
  Compare --> Compare: pick R
  Compare --> DiffRendered: render
  DiffRendered --> Synced: scroll
  Synced --> Inline: close
```

Diff source is gitoxide computing the patch between two `VersionRef` oids on the artifact's content blob. Code/markdown render in Monaco's diff viewer; SVG and Mermaid render as side-by-side panels with their underlying source diffed inline. A scroll-lock toggle synchronizes the two sides; on by default for code/markdown, off for SVG/Mermaid where the visual diff is the point.

### 7.10 WF-10 Element picker

**Source**: `[kqEaE]`. **Trigger**: Composer toolbar element-pick button or `Cmd/Ctrl-Shift-P`. **Surface**: overlay on active React/Pyodide Artifact pane. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Off
  Off --> Armed: pick toggle
  Armed --> Hovering: pointer move
  Hovering --> Picked: click
  Picked --> Off: insert chip
  Armed --> Off: Esc
  Hovering --> Off: Esc
```

The picker overlays a translucent inspector on the React/Sandpack iframe (or Pyodide canvas) with bounding-box highlights driven by `elementFromPoint` postMessage proxy. Esc cancels at any state. Clicking resolves the picked element to a CSS-selector path and inserts a typed reference chip in the form `@artifact:<id>#<selector>` into the Composer.

### 7.11 WF-11 Version timeline

**Source**: `[bkdzx]`. **Trigger**: VersionTimeline button on Artifact toolbar. **Surface**: right rail panel pinned to active Artifact. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Closed
  Closed --> Opened: open rail
  Opened --> Preview: highlight version
  Preview --> Checkout: Enter
  Checkout --> BackToHead: pick HEAD
  BackToHead --> Opened
  Opened --> Closed: close rail
```

The rail lists all gitoxide commits for the Artifact, each annotated with a semantic description sourced from the ArtifactHistory recipe ("fix off-by-one", "add edge case"). Hover/highlight previews diff in-place; Enter checks out the historical version, swaps the Artifact pane content, and sets a `HEAD-historical` badge in the tab. Returning to HEAD clears the badge and re-arms write operations (historical view is read-only).

### 7.12 WF-12 Artifact gallery (home)

**Source**: `[wRpqS]`. **Trigger**: open Project with no active Conversation. **Surface**: full-width gallery. **Status**: v1.0.

```mermaid
flowchart LR
  P[Project Open] --> G[Gallery Fetch]
  G --> FC[Filter Chips]
  FC --> SP[Sort Pick]
  SP --> CO[Card Open]
  CO --> A[ArtifactFocus]
```

The gallery is the Project's home surface when no Conversation is active. Thumbnail strategy per kind: code = first 8 lines syntax-highlighted; mermaid/svg = direct render at 256 px width; pdf/slides = first page; sheet = sparkline of first column; notebook = stack of cell-type icons. Right-click context menu pins/unpins; pinned cards float to a separate row at top with a 2 px `accent` edge.

### 7.13 WF-13 Detached artifact window

**Source**: `[ZjgQs]`. **Trigger**: ArtifactTab context menu → Detach. **Surface**: new Tauri window. **Status**: v1.0.

```mermaid
flowchart LR
  T[Tab context menu] --> D[Detach click]
  D --> S[Spawn Tauri Window]
  S --> R[Route /artifact/:id]
  R --> SE[Subscribe StudioEvent scope=artifactId]
  SE --> C[Close window]
  C --> RA[Re-attach to main]
```

Each detached window opens its own Tauri 2 webview with route `/artifact/:id`, subscribes to a scoped broadcast filtered by `artifactId`, and shares the same engine via the embedded `helios-engine` (ADR-0001). Closing the detached window re-attaches the artifact tab to the main window without state loss (active version, scroll, selection are persisted in the engine). `prefers-reduced-motion` suppresses the spawn animation; the new window appears at full opacity.

### 7.14 WF-14 Pyodide Python artifact

**Source**: `[tsHM5]`. **Trigger**: ArtifactCreate with `kind=notebook`. **Surface**: Pyodide notebook pane. **Status**: v1.0.

```mermaid
flowchart LR
  C[ArtifactCreate notebook] --> B[Pyodide Boot]
  B --> R[Cell Run]
  R --> O[stdout/stderr capture]
  O --> D[Display chart or table]
  D --> R
```

Pyodide runs in a dedicated `Web Worker` with a `MessagePort` bridge to the UI; the main thread never blocks. Package installation uses `micropip` against an allow-list (numpy, pandas, matplotlib, plotly, scipy, scikit-learn) — anything else fails closed. Cell execution is gated by the active permission mode: `ask` prompts before each run; `edit`/`agent` allow auto-run. `yolo` warning banner persists in the notebook header.

### 7.15 WF-15 React component (Marcus)

**Source**: `[uEOUc]`. **Trigger**: ArtifactCreate with `kind=code` (TSX). **Surface**: Sandpack iframe + Composer. **Status**: v1.0.

```mermaid
flowchart LR
  C[ArtifactCreate tsx] --> SB[Sandpack Boot]
  SB --> LR[Live Render]
  LR --> EP[Element Pick WF-10]
  EP --> CE[Composer edit + @element-ref]
  CE --> D[Diff applied]
  D --> LR
```

This is the UC-2 (Marcus) iteration loop. Sandpack runs the TSX inside an `iframe` sandbox isolated from the main window via `MessagePort`. The user picks an element via WF-10, references it in the Composer (`@artifact:<id>#<selector>`), and the engine emits a patch; the diff applies to the artifact source, gitoxide commits a new VersionRef, Sandpack hot-reloads. Loop continues until accepted.

### 7.16 WF-16 Memory citation expanded

**Source**: `[bT7OE]`. **Trigger**: hover or focus on `MemoryChip` / `CitationChip`. **Surface**: HoverCard popover. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> ChipIdle
  ChipIdle --> HoverPreview: hover/focus
  HoverPreview --> PinnedExpansion: click "Pin"
  PinnedExpansion --> AsOfTimeTravel: click "Open in time-travel"
  AsOfTimeTravel --> [*]
  HoverPreview --> ChipIdle: blur/Esc
  PinnedExpansion --> ChipIdle: close pin
```

Hovering the chip Recalls the underlying Episode and renders an 8-line preview in the HoverCard; on focus, the same path runs synchronously off Episode-cached body. Pinning expands the popover into a docked panel for longer reads. Clicking "Open in time-travel" pivots into WF-19 with the chip's `asOfHlc` pre-selected. Focus moves into the popover on expand (first focusable child) and returns to the originating chip on close, even if dismissed by backdrop click.

### 7.17 WF-17 Memory toast-with-undo

**Source**: `[eGcvf]`. **Trigger**: any `MemoryWrite` EngineEvent. **Surface**: bottom-right toast stack. **Status**: v1.0.

```mermaid
flowchart LR
  M[MemoryWrite EngineEvent] --> T[Toast 8s exposure]
  T -->|Undo| RB[Consolidator rollback]
  T -->|timeout/dismiss| S[Settle]
  RB --> ST[Tombstone Episode written]
  ST --> S
```

Every memory write — episodic, digest, project-knowledge — surfaces a toast: "Memory saved · [Undo]" with 8 s exposure. The opt-out UX guarantees the user can always retract a write before consolidation runs. Clicking Undo writes a tombstone Episode (Lunaris bi-temporal model preserves the original write but renders it invisible to recall ≥ tombstone HLC). Toast container is `aria-live="polite"`; reduced-motion suppresses slide animation while preserving the 8 s exposure window.

### 7.18 WF-18 Settings → Memory

**Source**: `[ip8Em]`. **Trigger**: Settings → Memory tab. **Surface**: SettingsHome Memory pane. **Status**: v1.0.

```mermaid
flowchart LR
  SO[Settings Open] --> MT[Memory Tab]
  MT --> RR[Recipe Toggle Rows]
  RR --> CR[Confirm Retain or Purge]
  CR --> AP[Apply]
  AP --> CP[ConsolidatorPort writes]
```

Each of the five v1.0 Recipes (scratchpad, episodic, digest, artifact-history, project-knowledge) has a toggle row plus a retention-window slider (1 d / 7 d / 30 d / forever). Disabling a Recipe prompts a Retain-or-Purge confirm: Retain keeps existing Episodes but stops new writes; Purge writes tombstones for every Episode under that Recipe via `ConsolidatorPort::tombstone`. "Forget conversation X" is a separate surface (filter by `ConversationId`) that writes scoped tombstones without disabling the Recipe globally.

### 7.19 WF-19 Bi-temporal time-travel `[v1.1-elastic]`

**Source**: `[7qjBj]`. **Trigger**: "Open in time-travel" from MemoryChip (WF-16) or History rail. **Surface**: full-window read-only replay. **Status**: `[v1.1-elastic]`.

```mermaid
stateDiagram-v2
  [*] --> Now
  Now --> AsOfPicker: open time-travel
  AsOfPicker --> ReadOnlyReplay: pick HLC
  ReadOnlyReplay --> Now: exit
  ReadOnlyReplay --> ResumeFork: [v1.1] fork
```

`[v1.1-elastic]` — full UX deferred. v1.0 ships **read-only as-of replay** surfaced from MemoryChip popover and the History rail: pick an HLC and the chat re-renders the Conversation as it existed at that time-point per Lunaris bi-temporal recall. The Composer is disabled in this mode; banner reads "Viewing as of <HLC>". Resume-from-as-of forks (creating a new Session branched from a historical HLC) await Lunaris API maturity and ship in v1.1.

### 7.20 WF-20 Incognito mode

**Source**: `[69dXY]`. **Trigger**: Cmd-K → "New Incognito Session" or TitleBar incognito toggle. **Surface**: chat surface with persistent banner. **Status**: v1.0.

```mermaid
flowchart LR
  T[Toggle Incognito] --> B[Indicator Banner shown]
  B --> SS[Session Start no-persist]
  SS --> X[Conversation closes]
  X --> AE[Auto-expire in-memory state]
```

Incognito Sessions write **zero** Episodes. The Scratchpad is in-memory only; nothing is sent to `MemoryPort::write`. The persistent banner uses `agent-purple` stripe + lock icon and is announced once on creation via polite live region. Closing the conversation prompts an exit confirmation if there's any uncommitted state, then auto-expires; reopening creates a fresh incognito Session, never restores prior state.

### 7.21 WF-21 Long-running agent

**Source**: `[N4c4O]`. **Trigger**: long-running prompt (e.g. multi-step Verify with sandbox exec). **Surface**: chat + SubagentOverlay + Composer Stop. **Status**: v1.0.

```mermaid
sequenceDiagram
  participant U as User
  participant S as Studio
  participant E as Engine
  participant W as Watchdog
  participant SB as Sandbox
  U->>S: PromptSubmit
  S->>E: dispatch
  E-->>S: Plan stream (TokenChunks)
  loop every 15s
    E-->>S: :ping keepalive
  end
  E->>SB: Verify exec
  SB-->>E: TestReport
  E-->>S: PhaseTransition (Verify→Reflect)
  U->>S: Stop click
  S->>E: cancel token
  E->>SB: cooperative cancel
```

`StreamWatchdog` enforces a 45 s idle timeout per `EngineEvent` arrival; absent traffic for >45 s triggers a hung-stream alert (zero false positives required on 10 k chaos runs per CLAUDE.md). The `:ping` keepalive every 15 s keeps the channel hot and resets the watchdog. User clicks Composer Stop → `StudioEvent::Cancel` → engine flips its `CancellationToken`; sandbox honors it cooperatively (in-flight tool call completes, then unwinds). SubagentOverlay surfaces any child Sessions spawned during the run.

### 7.22 WF-22 Permission mode cycle

**Source**: `[uJLRR]`. **Trigger**: TitleBar PermissionModeCycle pill click. **Surface**: TitleBar + scope-affected tool calls. **Status**: v1.0.

```mermaid
stateDiagram-v2
  ask --> edit: click
  edit --> agent: click
  agent --> yolo: click + confirm
  yolo --> ask: click
```

Cycling forward steps through `ask → edit → agent → yolo → ask`. Per-mode hook rules: `ask` runs PreToolUse with permission prompts on every tool; `edit` allows writes scoped to Project root; `agent` enables full tool access; `yolo` auto-approves all PreToolUse prompts. First entry into `yolo` triggers a confirm dialog with "I understand — enable yolo" and a 3-second pre-press lock to prevent accidental enabling.

### 7.23 WF-23 Checkpoint rewind `[v1.1-elastic]`

**Source**: `[3NsuQ]`. **Trigger**: PhaseGroup checkpoint chevron. **Surface**: PhaseGroup expanded + confirm dialog. **Status**: `[v1.1-elastic]`.

```mermaid
stateDiagram-v2
  [*] --> Checkpointing
  Checkpointing --> Listing: open chevron
  Listing --> PickCheckpoint: highlight
  PickCheckpoint --> ConfirmDestructive: [v1.1] click rewind
  ConfirmDestructive --> ApplyRewind: confirm
  ApplyRewind --> [*]
```

`[v1.1-elastic]` — destructive rewind UX is deferred. v1.0 ships **read-only listing** in the PhaseGroup expanded state: each phase shows its checkpoint with HLC, summary, and verify outcome. Users can read but not act. The destructive rewind path (collapse the conversation back to a checkpoint, discarding intermediate Episodes) requires careful tombstone semantics under bi-temporal recall and is deferred to v1.1.

### 7.24 WF-24 BYOK provider grid

**Source**: `[uUiJE]`. **Trigger**: ProviderGrid card "Configure" / "Test". **Surface**: BYOK form modal + ping result toast. **Status**: v1.0.

```mermaid
flowchart LR
  PC[Provider Card] --> CF[Configure Form]
  CF --> KS[Keychain Store ref-only]
  KS --> PT[Ping Test 4s timeout]
  PT -->|ok| CB[Configured Badge + Recall write]
  PT -->|fail| CF
  PT -->|3x 401| CB2[Circuit-break + lock form]
```

The form writes via `tauri-plugin-keychain`, storing only an opaque reference (never plaintext) — settings.toml records the keychain ref, not the secret. ProviderPing has a 4 s timeout and uses an exponential-backoff circuit breaker: 3 consecutive 401s within 60 s lock the form for 5 min and write a Recall episode flagging the provider. Successful ping writes a positive Recall episode and stamps the configured badge.

### 7.25 WF-25 Model picker dropdown

**Source**: `[KAxQ4]`. **Trigger**: Composer model pill or Settings → Models. **Surface**: ModelPicker dropdown. **Status**: v1.0.

```mermaid
stateDiagram-v2
  [*] --> Closed
  Closed --> Open: click pill
  Open --> ModelChoose: highlight row
  ModelChoose --> SingleOrTwoTier: pick mode
  SingleOrTwoTier --> Apply: confirm
  Apply --> Closed
```

In `single` mode the dropdown shows one Select; in `two-tier` mode two stacked Selects appear (Planner above Executor) per `TwoTierModel<P, E>`. Pricing ($/Mtok in/out) and latency badges come from a static catalog refreshed by ProviderPing every 5 min and on configuration. Default suggestion is Opus 4.7 (planner) + Haiku 4.5 (executor) — matches the canonical CLAUDE.md default.

### 7.26 WF-26 MCP integrations

**Source**: `[OaACw]`. **Trigger**: Settings → Plugins → Install MCP. **Surface**: install dialog + tool registry update. **Status**: v1.0 (stdio only; http/sse `[v1.1-elastic]`).

```mermaid
sequenceDiagram
  participant U as User
  participant S as Studio
  participant E as Engine
  participant M as MCPManager
  participant SR as MCPServer
  U->>S: Install MCP
  S->>E: SettingsUpdate plugins
  E->>M: spawn child process (stdio)
  M->>SR: initialize handshake
  SR-->>M: tool list
  M-->>E: register tools
  U->>S: prompt invoking tool
  S->>E: dispatch
  E->>M: tool call
  M->>SR: stdio request
  SR-->>M: response
  M-->>E: result
```

v1.0 supports **stdio MCP only**; HTTP/SSE transports are `[v1.1-elastic]`. Server lifecycle is owned by `helios-engine`'s `MCPManager`: spawn on install, terminate on uninstall, restart on crash with backoff. Tool list is registered once at handshake and cached; servers re-handshake on Studio restart.

### 7.27 WF-27 Share read-only URL `[v1.1-elastic]`

**Source**: `[CtExL]`. **Trigger**: Cmd-K → "Share Conversation" or chat header share button. **Surface**: share dialog. **Status**: `[v1.1-elastic]`.

```mermaid
flowchart LR
  SC[Share click] --> SN[Snapshot Conversation]
  SN --> LV[Local Viewer ships v1.0]
  SN --> SU[Signed URL upload v1.1]
  SU --> ER[External Reader v1.1]
```

`[v1.1-elastic]` — v1.0 ships **local viewer only**: snapshot the Conversation to a self-contained HTML file (with embedded artifacts up to a size cap) saved to disk. Upload + cloud-hosted reader is deferred to v1.1 because hosting service selection, signed-URL auth, and abuse prevention are out of scope for v1.0.

### 7.28 WF-28 Mobile (<768) Vaul sheet `[v1.1-elastic]`

**Source**: `[DrmHx]`. **Trigger**: viewport `<768 px`. **Surface**: Vaul mobile sheet replacing sidebar. **Status**: `[v1.1-elastic]`.

```mermaid
flowchart LR
  NV[Narrow Viewport <768] --> SH[Sidebar Hide]
  SH --> VS[Vaul Sheet swipe-up]
  VS --> SP[Section Pick]
  SP --> CR[Close + restore focus]
```

`[v1.1-elastic]` — Helios Studio is desktop-first in v1.0; the mobile sheet implementation is deferred. The diagram captures the layout intent only: the sidebar collapses below 768 px and a Vaul-driven swipe-up sheet exposes navigation. Active development of mobile UX awaits resolution of multi-window Tauri behavior on iPad/Surface form-factors and is not on the v1.0 critical path.

### 7.29 WF-29 Tauri tray HUD `[v1.1-elastic]`

**Source**: `[fte0n]`. **Trigger**: macOS menu bar / Windows system tray click. **Surface**: tray icon (v1.0) + HUD popover (`[v1.1-elastic]`). **Status**: `[v1.1-elastic]`.

```mermaid
flowchart LR
  TC[Tray click] --> H[Mini HUD: active Sessions + last toast]
  H --> CR[Click row]
  CR --> BF[Bring main window to front + focus row]
```

`[v1.1-elastic]` — the **tray icon ships in v1.0** (basic show/hide of main window). The mini-HUD popover (active Sessions, last 3 memory toasts, quick incognito spawn) is deferred to v1.1 because it requires per-OS native popover work (macOS NSStatusItem, Windows NotifyIcon) outside the v1.0 critical path.

### 7.30 WF-30 Settings home

**Source**: `[KYqLz]`. **Trigger**: Cmd-K → "Settings" or `helios://settings/<tab>` deep link. **Surface**: SettingsHome modal/route. **Status**: v1.0.

```mermaid
flowchart LR
  SO[Settings Open] --> TP[Tab Pick]
  TP --> FE[Form Edit]
  FE --> SV{Validate}
  SV -->|fail| FE
  SV -->|pass| CW[Cascade Writeback]
  CW --> CD[settings_update IPC]
```

Tabs are deep-linkable via `helios://settings/<tab>` (e.g. `helios://settings/providers`). Each form runs zod validation before commit; failures highlight fields with `aria-invalid` + inline error. Writeback chooses cascade level — user / project / local / session — per field annotation in the schema; the cascade icon next to each field tells the user where their change will land before they save.

---

## 8. Reconciliation

### 8.1 shadcn primitives don't fit chat-loop semantics

- **Observation**: `MessageBubble`, `Composer`, `PhaseGroup`, `ArtifactTab` carry too much streaming + state-machine semantics for shadcn's drop-in primitives. shadcn `<Card>`/`<Textarea>` don't model token-stream lifecycle, autosize-12-line caps, or per-phase active/passed/failed.
- **Impact**: Forcing shadcn here would create either dead state (props ignored) or wrapper-on-wrapper indirection.
- **Resolution**: CL-2/3/4/6 are bespoke on Radix primitives (ScrollArea, Tooltip, Popover, Tabs). CL-1/5/7 + composites WF-05/30 still use shadcn. Documented in §1 Locked decisions row 1 and §6 per-component "Primitive" annotations.

### 8.2 `.pen` vs blueprint disagree on PermissionMode default

- **Observation**: `.pen` source `[uJLRR]` shows the pill default state as `ask`; blueprint §15 specifies `edit` as the default for first-launch users.
- **Impact**: Conflict between visual ground truth and behavioral ground truth.
- **Resolution**: Per the conflict rule (§1 row 7) — blueprint wins behavioral. Default is `edit`. The `.pen` frame will be updated in a follow-up design pass; this spec records `edit` as authoritative in §6.20.

### 8.3 AAA-on-chat is dark-mode-only — honest disclaimer

- **Observation**: `accent` on `bg-deep` light measures 4.01:1 (§5.3). AAA at 7:1 is mathematically unreachable on this color pair without changing tokens.
- **Impact**: Marketing material claiming "AAA chat surface" without qualification would be false.
- **Resolution**: §5.2 explicitly scopes AAA aspiration to **chat surfaces in dark mode only**, citing dark-mode `fg-primary`/`fg-secondary` measurements (17.14:1, 7.62:1). Light-mode chat is AA. Surfaces outside chat are AA both modes.

### 8.4 v1.1-elastic flag rationale per flow

- **Observation**: Five flows carry `[v1.1-elastic]` (WF-19, WF-23, WF-27, WF-28, WF-29). Mixing aspirational and shipping items in one spec risks misreading scope.
- **Impact**: Engineering could waste effort building deferred features; PMs could promise unshipped UX.
- **Resolution**: Each elastic flow has a one-line note in §1 v1.0 vs `[v1.1-elastic]` table and a banner in its §7 entry. Reasons: WF-19 awaits Lunaris as-of resume API; WF-23 needs tombstone semantics under bi-temporal recall; WF-27 needs hosting/auth infra; WF-28 needs multi-window mobile UX work; WF-29 needs per-OS native popover code. None are critical path for v1.0 ship gate.

### 8.5 WCAG 2.2 (not 2.1) is the enforced standard

- **Observation**: The community standard upgraded from 2.1 to 2.2 in late 2024. Newer SCs apply.
- **Impact**: Components that pass 2.1 AA can fail 2.2 AA on the new SCs.
- **Resolution**: §5.1 explicitly references WCAG 2.2 SCs: 2.4.11 (focus not obscured — minimum), 2.5.8 (target size — 24×24 minimum, 44×44 recommended; we ship recommended), 3.3.7 (redundant entry — BYOK never re-asks for stored keys), 3.3.8 (accessible auth — keychain-backed, no cognitive challenge). CI's axe-core config is pinned to WCAG 2.2.

### 8.6 `fg-tertiary` fails AA in both modes — restricted, not deprecated

- **Observation**: `fg-tertiary` measures 3.55:1 dark, 3.36:1 light — both below AA's 4.5:1 threshold for normal text.
- **Impact**: Naive use on body text would fail compliance for ~10 % of users.
- **Resolution**: §5.3 enforcement note (a) restricts `fg-tertiary` to ≥18 pt large text or non-text decoration only. Lint rule blocks the token in selectors that don't satisfy this constraint. The token is retained because it's necessary for visual hierarchy on captions and metadata at large sizes (e.g. PhaseGroup duration text at 20 px).

### 8.7 Tokens duplicated across CSS vars and Tailwind aliases — not a defect

- **Observation**: `--helios-bg-panel` and `bg-bg-panel` (Tailwind alias) name the same color twice.
- **Impact**: Could be mistaken for drift risk.
- **Resolution**: Tailwind aliases resolve through `var(--helios-*)` (see §2.1). The CSS var is the single source of truth; Tailwind is a syntactic layer. Theme switching mutates only the CSS vars, so Tailwind classes stay correct without recompilation.

---

## 9. Appendix — Component Mega-Table

| Component | CL/WF | Primitive | Key props | Key states | Key events | A11y class | Pen frame |
|---|---|---|---|---|---|---|---|
| Button | CL-1 | shadcn `<Button>` + CVA | variant, size, asChild, isLoading | default/hover/active/pressed/disabled/loading | onClick → ActionDispatch | role=button, focus-ring, aria-busy | `[w2SC9]` |
| MessageBubble | CL-2 | bespoke / Radix ScrollArea | message, role, streaming, citations | streaming/finalized/edited/incognito | onCopy/onCite/onBranch/onFork → MessageInteract | role=article, aria-live polite while streaming | `[sw12S]` |
| Composer | CL-3 | bespoke (textarea + Radix) | value, onSubmit, permissionMode, modelId | idle/typing/slash-open/mention-open/streaming-cancel-armed | onSubmit → PromptSubmit | role=textbox, aria-multiline, no Tab trap | `[PBOx8]` |
| PhaseGroup | CL-4 | bespoke | phases[], variant | per-cell pending/active/passed/failed/skipped | onPhaseClick → PhaseFocus | role=region, roving-tabindex, aria-current=step | `[ZODsL]` |
| StatusPill | CL-5 | shadcn `<Badge>` + CVA | variant, size, dot, icon, pulse | static/pulsing | (display only) | aria-label="Status: …", icon required | `[WAOir]` |
| SubagentPill | CL-5 | shadcn `<Badge>` (variant=agent-*) | variant=agent-planner/executor | static/pulsing | (display only) | aria-label, icon required | `[WAOir]` |
| ArtifactTab | CL-6 | bespoke / Radix Tabs | artifactId, kind, active, dirty | idle/active/dirty/error | onSelect → ArtifactFocus, onClose → ArtifactClose | role=tab, aria-selected, roving-tabindex | `[EouPq]` |
| PaneToggle | CL-6 | bespoke segmented | value="chat\|artifact\|split" | idle/active | onChange | role=group, aria-pressed | `[EouPq]` |
| MemoryChip | CL-7 | shadcn `<Badge>` + Radix `<HoverCard>` | recipeKind, episodeId, asOfHlc, preview | idle/preview/pinned/time-travel | onOpen → MemoryDrill, onTimeTravel → WF-19 | role=button, aria-haspopup=dialog, describedby chain | `[iZobC]` |
| CitationChip | CL-7 | shadcn `<Badge>` + Radix `<HoverCard>` | kind="memory\|file\|url\|artifact" | idle/preview/pinned | onOpen | role=button, aria-haspopup=dialog | `[iZobC]` |
| Iconography | CL-8 | lucide-react | name, size 14/16/20/24, strokeWidth | n/a | n/a | aria-hidden by default; sr-only label when semantic | `[CZMqZ]` |
| Cmd-K Palette | WF-05 | shadcn `<Command>` + Radix `<Dialog>` | open, onOpenChange, initialQuery | hidden/open/filtering/dispatch | onSelect → PaletteAction | role=dialog modal, focus trap, aria-activedescendant | `[cVwPm]` |
| SlashMenu | WF-03 | bespoke / Radix Popover | open, anchor, query | idle/open/filtering/selected/inserted | onSelect | role=listbox, aria-controls Composer | `[TWQUy]` |
| MentionPicker | WF-04 | bespoke / Radix Popover | open, anchor, query | idle/open/section/resolve/insert | onSelect | role=listbox, type-ahead | `[t4ZDv]` |
| BranchTree | WF-07 | bespoke (SVG edges) | sessions[], currentSessionId, variant | linear/forked/switch | onSelect → SessionSwitch, onFork → SessionFork | role=tree, aria-level, treeitem rows | `[2eqZZ]` |
| ArtifactTabStrip | WF-08 | bespoke composing CL-6 | tabs[], activeId, onReorder | no-overflow/overflow/dragging | onReorder → ArtifactReorder | role=tablist horizontal, Home/End | `[wTVIh]` |
| VersionTimeline | WF-11 | bespoke (gitoxide log) | artifactId, versions[], onCheckout | idle/comparing/historical | onCheckout → ArtifactCheckout, onCompare → WF-09 | role=feed, aria-busy on stream | `[bkdzx]` |
| ArtifactGallery | WF-12 | bespoke grid of `<Card>` | artifacts[], filter, sort | idle/filtered/sorted | onOpen → ArtifactFocus, onPin | role=grid, 2-D arrow nav | `[wRpqS]` |
| SettingsHome | WF-30 | shadcn `<Tabs>` vertical + `<Form>` | activeTab, onSave | clean/dirty/saving/saved/error | onSave → SettingsSaved | role=tablist vertical, aria-controls panel | `[KYqLz]` |
| ProviderGrid | WF-24 | shadcn `<Card>` grid | providers[], onConfigure, onTest | missing-key/verifying/configured/error | onConfigure, onTest | role=region, row-major Tab order | `[uUiJE]` |
| ModelPicker | WF-25 | shadcn `<Select>` custom rows | value, role=planner\|executor\|single | loading/empty/error/ready | onChange → ModelChanged | role=combobox, aria-describedby in two-tier | `[KAxQ4]` |
| SubagentOverlay | CH-3 | bespoke fixed overlay | subagents[], onFocus, onCancel | running/complete/cancelling/failed | onFocus → SubagentFocus, onCancel | role=region, aria-live=polite | `[tyqB2]` |
| PermissionModeCycle | WF-22 | bespoke pill | mode, onChange | ask/edit/agent/yolo | onChange → PermissionModeChanged | role=button, aria-pressed cycle | `[uJLRR]` |

---

## 10. Open Questions

- **PNG screenshot exports per WF** — deferred. Requires headless Pencil render pipeline; binary churn in PRs is a regression risk. Track in §1 row 10.
- **Storybook stories covering every component × state** — post-Phase 14. v1.0 ships unit + Playwright; full Storybook matrix follows once components stabilize.
- **Playwright visual-regression baselines per breakpoint** — capture xl/lg/md (1440/1200/900) and dark/light, gated by Chromatic-style image diff. Owner TBD in Phase 17.
- **Performance budgets per surface** — explicit LCP/CLS/INP targets per route (chat ≤ 1.0 s LCP, gallery ≤ 1.5 s LCP, settings ≤ 0.8 s LCP). Currently captured only as global "Lighthouse > 95"; needs surface-level table.
- **RTL / locale layout audit** — v1.0 ships English-only LTR. Logical-property usage (`margin-inline-start`, etc.) is recommended but not enforced. RTL pass scheduled for v1.1.
- **External a11y audit before v1.0 GA** — internal axe-core + manual keyboard pass is enforced; engaging an outside auditor (e.g. Deque, TPGi) is recommended but not budgeted.
- **v1.1 mobile redesign** — captured in WF-28 banner; needs design refresh, not just code.
- **Printer / PDF stylesheet for shared transcripts** — v1.0 share path produces an HTML snapshot only; print-optimized CSS (paged media, page breaks before phase boundaries) is deferred.
- **Color-blindness simulation tests** — protanopia/deuteranopia/tritanopia automated checks beyond static contrast. Currently relies on the no-info-by-color-alone rule.
- **Forced-colors mode polish** — §5.6 contract is documented but the actual high-contrast pass is not yet captured in CI; needs a fixture matrix.
