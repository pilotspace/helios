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

_TBD: design source provenance (`.pen` frame map), locked decisions list, what's in v1.0 vs `[v1.1-elastic]` flags, how this doc is consumed by phases 2/3/7/9/10/11/12/13/14/17, vocabulary alignment with `.planning/CONTEXT.md`._

---

## 2. Design Tokens

### 2.1 Color tokens (light + dark, 17 colors)

_TBD: full token table (light + dark hex), CSS custom-property declarations under `:root[data-theme=...]`, Tailwind `theme.extend.colors` aliases consuming the vars, usage rules (when accent vs accent-weak; never raw hex in components)._

### 2.2 Typography tokens

_TBD: Geist Sans / Fraunces / Geist Mono, 7-step scale per `[N2XGuv]` § Typography scale frame, font-feature-settings for Geist (`'cv01'`, `'cv11'`), Fraunces (`'opsz'` axis), Geist Mono (`'liga' 0`)._

### 2.3 Spacing & radius

_TBD: 6-step 4px grid (4/8/12/16/24/32), 3 radius steps (6/10/12) + `radius-full`, where each applies — per `[N7LIRB]`._

### 2.4 Shadow & blur tokens

_TBD: shadow-sm / shadow-md / shadow-lg / shadow-overlay, backdrop-blur for popovers (8px) and the Cmd-K palette (12px), elevation rules._

---

## 3. Motion Ladder

_TBD: 4-rung motion ladder (instant 80–120 ms / quick 150–200 ms / standard 200–300 ms / emphasized 300–450 ms / hero 500–650 ms), 3 easings (workhorse `cubic-bezier(0.22,1,0.36,1)`, hero `cubic-bezier(0.16,1,0.3,1)`, resize `cubic-bezier(0.4,0,0.2,1)`), `prefers-reduced-motion` contract (collapse to `instant` rung; cross-fade only)._

---

## 4. Type & Spacing Scales

_TBD: visual rhythm rules (when serif vs sans vs mono), max measure (66ch body, 72ch chat), line-height stacks per scale, vertical rhythm anchored to space-2 (8px) baseline._

---

## 5. Accessibility Contract

### 5.1 WCAG 2.2 AA gates (enforced on every shipped component)

_TBD body._

### 5.2 AAA aspirational on chat surface (dark-mode only)

_TBD body — honest scope: `MessageBubble`, `Composer`, `PhaseGroup` hit AAA in dark only because contrast audit shows `accent`/`agent-blue` on light bg fail AA._

### 5.3 Contrast audit results

_TBD: cite the 10-row contrast table verbatim from `<execution_context>`, mark `fg-tertiary` body-text restriction (≥18pt large only), mark `accent` light-mode body-text → `accent-fg` on `accent` background substitution._

### 5.4 Keyboard model (Cmd-K, Tab order, focus trap, escape behavior)

_TBD body._

### 5.5 Screen reader contract (ARIA, live regions, announcements)

_TBD body — debounced live region for streaming `TokenChunk`; per-phase announcements; tool-card open/close; subagent spawn/finish._

### 5.6 Reduced motion / forced colors / high contrast

_TBD body — `prefers-reduced-motion`, `forced-colors`, `prefers-contrast: more`._

---

## 6. Component Matrix

### 6.1 CL-1 Button

_TBD: per anatomy/props/states/events/a11y/tokens template, Source `[w2SC9]`._

### 6.2 CL-2 MessageBubble

_TBD: Source `[sw12S]`._

### 6.3 CL-3 Composer

_TBD: Source `[PBOx8]` — 4 states (idle / typing / slash-open / mention-open)._

### 6.4 CL-4 PhaseGroup

_TBD: Source `[ZODsL]` — Plan/Act/Verify/Reflect ribbon._

### 6.5 CL-5 Status & Subagent pills

_TBD: Source `[WAOir]`._

### 6.6 CL-6 ArtifactTab + Toggle

_TBD: Source `[EouPq]`._

### 6.7 CL-7 MemoryChip + CitationChip

_TBD: Source `[iZobC]`._

### 6.8 CL-8 Iconography

_TBD: Source `[CZMqZ]` — `lucide-react` palette._

### 6.9 Composite: Cmd-K palette (WF-05)

_TBD: shadcn `<Command>`, Source `[cVwPm]`._

### 6.10 Composite: SlashMenu (WF-03)

_TBD: bespoke on Radix Popover, Source `[TWQUy]`._

### 6.11 Composite: MentionPicker (WF-04)

_TBD: bespoke on Radix Popover, Source `[t4ZDv]`._

### 6.12 Composite: BranchTree (WF-07)

_TBD: bespoke, Source `[2eqZZ]`._

### 6.13 Composite: ArtifactTabStrip (WF-08)

_TBD: bespoke, Source `[wTVIh]`._

### 6.14 Composite: VersionTimeline (WF-11)

_TBD: bespoke, Source `[bkdzx]`._

### 6.15 Composite: ArtifactGallery (WF-12)

_TBD: bespoke, Source `[wRpqS]`._

### 6.16 Composite: SettingsHome (WF-30)

_TBD: shadcn `<Tabs>` + `<Form>`, Source `[KYqLz]`._

### 6.17 Composite: ProviderGrid (WF-24)

_TBD: shadcn `<Card>` grid, Source `[uUiJE]`._

### 6.18 Composite: ModelPicker (WF-25)

_TBD: shadcn `<Select>` + custom row, Source `[KAxQ4]`._

### 6.19 Composite: SubagentOverlay (CH-3)

_TBD: bespoke, Source `[tyqB2]`._

### 6.20 Composite: PermissionModeCycle (WF-22)

_TBD: bespoke pill, Source `[uJLRR]`._

---

## 7. Flow Catalog (WF-01..WF-30)

### 7.1 WF-01 First-launch (BYOK / Pro trial)

_TBD: linear flow, Source `[SigW6]`._

### 7.2 WF-02 Empty state — suggestion chips

_TBD: linear flow, Source `[yzeGC]`._

### 7.3 WF-03 Slash menu

_TBD: stateful, Source `[TWQUy]`._

### 7.4 WF-04 @-mention picker

_TBD: stateful, Source `[t4ZDv]`._

### 7.5 WF-05 Cmd-K palette

_TBD: stateful, Source `[cVwPm]`._

### 7.6 WF-06 Keyboard shortcuts

_TBD: linear, Source `[CiKz0]`._

### 7.7 WF-07 Branching arrows + tree

_TBD: stateful, Source `[2eqZZ]`._

### 7.8 WF-08 Multi-artifact tab strip + overflow

_TBD: linear, Source `[wTVIh]`._

### 7.9 WF-09 Side-by-side full diff

_TBD: stateful, Source `[lnBrI]`._

### 7.10 WF-10 Element picker

_TBD: stateful, Source `[kqEaE]`._

### 7.11 WF-11 Version timeline

_TBD: stateful, Source `[bkdzx]`._

### 7.12 WF-12 Artifact gallery (home)

_TBD: linear, Source `[wRpqS]`._

### 7.13 WF-13 Detached artifact window

_TBD: linear, Source `[ZjgQs]`._

### 7.14 WF-14 Pyodide Python artifact

_TBD: linear, Source `[tsHM5]`._

### 7.15 WF-15 React component (Marcus)

_TBD: linear, Source `[uEOUc]`._

### 7.16 WF-16 Memory citation expanded

_TBD: stateful, Source `[bT7OE]`._

### 7.17 WF-17 Memory toast-with-undo

_TBD: linear, Source `[eGcvf]`._

### 7.18 WF-18 Settings → Memory

_TBD: linear, Source `[ip8Em]`._

### 7.19 WF-19 Bi-temporal time-travel `[v1.1-elastic]`

_TBD: stateful, Source `[7qjBj]`._

### 7.20 WF-20 Incognito mode

_TBD: linear, Source `[69dXY]`._

### 7.21 WF-21 Long-running agent

_TBD: sequenceDiagram (engine↔UI), Source `[N4c4O]`._

### 7.22 WF-22 Permission mode cycle

_TBD: stateful, Source `[uJLRR]`._

### 7.23 WF-23 Checkpoint rewind `[v1.1-elastic]`

_TBD: stateful, Source `[3NsuQ]`._

### 7.24 WF-24 BYOK provider grid

_TBD: linear, Source `[uUiJE]`._

### 7.25 WF-25 Model picker dropdown

_TBD: stateful, Source `[KAxQ4]`._

### 7.26 WF-26 MCP integrations

_TBD: sequenceDiagram (engine↔server), Source `[OaACw]`._

### 7.27 WF-27 Share read-only URL `[v1.1-elastic]`

_TBD: linear, Source `[CtExL]`._

### 7.28 WF-28 Mobile (<768) Vaul sheet `[v1.1-elastic]`

_TBD: linear, Source `[DrmHx]`._

### 7.29 WF-29 Tauri tray HUD `[v1.1-elastic]`

_TBD: linear, Source `[fte0n]`._

### 7.30 WF-30 Settings home

_TBD: linear, Source `[KYqLz]`._

---

## 8. Reconciliation

_TBD: numbered findings — (1) shadcn-fits-poorly exceptions; (2) `.pen`-vs-blueprint behavior conflicts found during writing; (3) AAA-on-chat aspirational caveat; (4) elastic-flag rationale per WF-19/23/27/28/29; (5) blueprint §15 says WCAG 2.1 AA, this spec upgrades to 2.2 AA._

---

## 9. Appendix — Component Mega-Table

_TBD: one-glance table, columns: `Component | Primitive | Key props | States | Events emitted | A11y class`. 20+ rows covering CL-1..CL-8 + 12 composites._

---

## 10. Open Questions

_TBD: anything parked for follow-up (PNG screenshot exports, Storybook stories, visual-regression baselines, additional tokens not in `.pen`)._
