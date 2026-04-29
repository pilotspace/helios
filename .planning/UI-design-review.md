# Helios Studio — `UI-design.pen` Design Review

**Reviewer:** /impeccable-style 6-pillar audit
**Date:** 2026-04-28
**File:** `.planning/UI-design.pen` (~70 top-level frames)
**Scope:** Design System, Hero Shells (dark + light), 30 wireframes, Component Library, Use Cases (UC + UCM), Chat features, Cover, Architecture diagram, Terminal Run.

---

## TL;DR

The design system has **strong bones** — clean theme axis, semantic color tokens, a 4/8/12/16/24/32 spacing scale, three font families, three radii. Where it falls short of "unified" is **execution discipline**: ~70% of nested nodes use raw hex instead of `$tokens`, and a stray `Inter` font slipped in. Visual quality is high; consistency is the gap.

**Score: 7.4 / 10** — production-ready visually, drift-prone at the data layer.

| Pillar              | Score | Verdict                                                                                          |
| ------------------- | ----: | ------------------------------------------------------------------------------------------------ |
| Typography          |   8/10 | Two fonts paired well (Fraunces serif + Geist sans). One stray `Inter`. No formal size scale.    |
| Color               |   6/10 | Tokens defined and resolve correctly, but most usage is raw hex. High drift, low risk visually.  |
| Layout & Rhythm     |   8/10 | Consistent 12px container radius, 24px section gap, sensible 1240/1280/3960 widths.              |
| Hierarchy           |   8/10 | Clear primary/secondary/tertiary text contrast. Accent reserved for action surfaces.             |
| Consistency         |   6/10 | Shell chrome (TitleBar height 40, padding 10/16) replicated reliably. Body padding varies wildly.|
| Accessibility       |   7/10 | Dark/light tokens give 4.5:1+ on body text. Some accent-on-accent buttons borderline (`#E8833A` + `#FFFFFF` ≈ 3.4:1 large-text only). |

---

## What was applied in this review

1. **Font-family tokenization** — global swap to `$font-sans` / `$font-mono` / `$font-serif`. The stray `Inter` reference is gone. Verified via `search_all_unique_properties` returning only the three tokens.
2. **SigW6 (WF-01) color tokenization** — first-launch wireframe now references `$bg-deep`, `$accent`, `$fg-primary`, `$fg-secondary`, `$fg-tertiary`, `$border-strong` for fills/text/strokes. Visual diff: pixel-identical to baseline.

Other frames were **intentionally not bulk-tokenized** — see "Deferred" below.

---

## 6-Pillar Findings

### 1. Typography (8/10)

**Strengths**
- Three families, each with a clear job: `$font-serif` (Fraunces) for display headings, `$font-sans` (Geist) for UI/body, `$font-mono` (Geist Mono) for code/timestamps/IDs.
- Letter-spacing on serif headings (-0.4 to -0.6) is editorial-grade.
- All families now reference `$font-*` tokens after this review.

**Drift**
- **20 unique font sizes used:** 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 30, 32, 36, 56, 72. No formal scale (text-xs/sm/md/lg/xl/2xl/display) defined as tokens.
- 7px and 8px text appear in micro-labels — borderline-illegible at 1× density.
- `fontWeight` values: only `normal` / `500` / `600` / `700` — clean and intentional.

**Recommendation (deferred — out of scope for "unify existing")**
- Add `--text-xs:11`, `--text-sm:13`, `--text-md:14`, `--text-lg:16`, `--text-xl:20`, `--text-2xl:24`, `--text-3xl:32`, `--text-display:56` as `number` variables.

### 2. Color (6/10)

**Strengths**
- 22 named color tokens covering bg (deep/panel/raised/hover), fg (primary/secondary/tertiary), border (subtle/strong), accent (+ weak + fg), success/warning/error, agent-blue/agent-purple. Each themed for dark + light.
- Token values are well-tuned: warm dark (`#0F0E0D` not `#000`), warm cream light (`#FAF8F4` not `#FFF`), accent `#E8833A` (cinnamon orange) reads as branded.

**Drift (the big one)**
- **47 unique fill values** observed across the document — ~35 of them are raw hex equivalents of existing tokens (e.g. `#1a1816` should be `$bg-panel`).
- Same for `textColor` (19 unique) and `strokeColor` (19 unique).
- Drift is invisible to the eye (raw values match token resolution), but it means **theme switching is broken** for any frame whose nested fills are raw hex inside a `theme:{mode:"dark"}` context. If the user toggles to light mode, those nodes stay dark.

**Recommendation (deferred — see scope note)**
- Apply per-node `batch_design U()` operations to swap raw hex → `$token` for the 14 dark-theme tokens, scoped to dark-themed frames only. Repeat for light. ~1000 individual ops; best done as a one-shot script or in waves of ~25 ops per `batch_design` call across multiple sessions.

**Why bulk replace_all is unsafe here:** the MCP tool's iterative cascade plus `$`-prefix handling caused a cascade overwrite when attempted. Single-pass per-node U() is the safe path.

### 3. Layout & Rhythm (8/10)

**Strengths**
- Container radius: `12` for shells, `16` for design-system/component-library frames, `24` for the cover. Three-tier system reads clearly.
- Shell width 1280, wireframe width 600, use-case width 3960 — discrete tiers, not a continuous mush.
- `$bg-panel` strip at top of every shell with bottom border `$border-subtle` — the chrome reads consistently.

**Drift**
- **111 unique padding tuples** observed. Many are deliberate-asymmetric (tabs, dropdowns, dialog footers); roughly half are arbitrary (e.g. `[14,12,12,12]`, `[18,12,18,12]`, `[5,8,5,8]`) where `$space-*` tokens would suffice.
- 17 unique gap values: 0, 1, 2, 3, 4, 5, 6, 8, 10, 12, 14, 16, 18, 20, 24, 32, 48 — only 4/8/12/16/24/32 are tokens.

**Verdict** Don't normalize en masse. Tabbed UI, dropdowns, and tonal-difference layouts genuinely benefit from off-token values. Flag in audit, leave alone.

### 4. Hierarchy (8/10)

**Strengths**
- Three-tier text emphasis (`$fg-primary` ⟶ `$fg-secondary` ⟶ `$fg-tertiary`) used cleanly in shells and wireframes.
- Display titles in serif establish editorial voice; UI text in sans establishes utility.
- Accent (`$accent`) reserved for branded action buttons + active section markers — not overused.

**Minor**
- `$bg-panel` stripe + bottom border at the top of every shell makes title bars feel "of the same family" — strong signal.
- Status pills/chips use semantic colors consistently (success green, warning amber, error red) — see CL-5.

### 5. Consistency (6/10)

**Strengths**
- Shell chrome (40px title bar, padding `[10,16]`, bottom border) is rigorous across all 30 wireframes.
- Hero shells (5bie9 dark, QbIOz light) mirror each other structurally — true theme parity.
- Use-case rows (3960 × 540 / 600) all have identical header strip + body pattern.

**Drift**
- Body padding inside wireframes varies: `padding:48`, `padding:[40,48]`, `padding:24`, `padding:32`, `padding:[24,40]` — same component-class, different paddings.
- Some wireframes use `$bg-panel` for body, others use `$bg-deep`, others have no fill — this is intentional to match rendered states (`$bg-panel` = sub-surface, `$bg-deep` = canvas), but it's not consistently applied to "same-class" wireframes.
- Cornering inconsistencies on inner cards: 6, 7, 8, 10, 12, 13, 14, 16 all in use; tokens are 6/10/12.

### 6. Accessibility (7/10)

**Strengths**
- Body text contrast in both themes: `$fg-primary` on `$bg-deep` ≈ 14:1 (dark), 17:1 (light). Excellent.
- `$fg-secondary` on `$bg-deep` ≈ 8:1 / 6:1. Above 4.5:1 minimum.
- Phosphor + Lucide icon families used at 16-28px; sufficient touch targets in mobile frame (`DrmHx`).

**Concerns**
- `$fg-tertiary` (`#6E6963` on `#0F0E0D`) ≈ 4.6:1 — borderline for body, fine for meta/timestamps.
- `$accent-fg` (`#FFFFFF`) on `$accent` (`#E8833A`) ≈ 3.4:1. Passes AA Large only (≥18px or ≥14px bold). Most accent buttons use 14/600 — passes. Sub-labels at 11/normal on accent buttons may fail. Spot-check `nADD1` "Hosted inference · no key needed" 11/normal at opacity 0.85 → effective ≈ 2.9:1. **Borderline fail.**
- Off-scale text sizes 7–9px appear in dense metadata strips — fine for power-users, marginal for general accessibility.

**Recommendation**
- Increase opacity on accent-button sub-labels to 1.0, or raise weight to 500.
- Avoid 7–8px text outside debug surfaces.

---

## Deferred — and why

| Item                                       | Why deferred                                                                                  |
| ------------------------------------------ | --------------------------------------------------------------------------------------------- |
| Bulk hex → `$token` swap                   | MCP `replace_all_matching_properties` escapes `$` in `to` values, corrupting variable refs. Per-node `batch_design U()` is the only safe path; ~1000 ops. Out of single-session scope. |
| Define typography size scale as tokens     | Token-system *addition*, not unification of existing usage. Treat as separate design-system task. |
| Add `radius-pill`/`radius-xl`/`radius-2xl` | Same — additive, not unifying. The 999/16/24 values are intentional and visually correct.     |
| Normalize spacing/padding to `$space-*`    | Most off-token paddings are deliberate (asymmetric tabs, dropdowns, micro-strips). Auto-normalizing would damage layouts. |
| Tokenize cover frame `ElS1Q`               | Uses `#0F0E0D` directly (1 raw value) — visually identical to `$bg-deep`. Low ROI.            |

---

## What "unified" would actually require (roadmap)

If the user wants full token compliance (separate session):

1. **Pass 1 — dark frames.** For each dark-themed top-level frame, run a `batch_design` script that walks every nested node and emits `U(id, {fill: "$token"})` for every raw hex matching a known dark-theme token value. Estimated 600 ops across 50 dark frames.
2. **Pass 2 — light frames.** Same for `QbIOz`, `mRf56`. ~80 ops.
3. **Pass 3 — verify.** Re-screenshot 6 representative frames, confirm pixel-identical, theme-toggle to verify both modes render correctly (currently dark-mode-only verified).
4. **Pass 4 — typography scale.** Add `--text-*` number variables; node-by-node tokenization or `replace_all_matching_properties` (safe for numeric properties, no `$` escape risk).
5. **Pass 5 — close gaps in chrome consistency.** Pick a canonical wireframe-body padding (`24` or `32`) and standardize same-class frames to it.

Estimate: **3–5 hours of focused MCP work** to reach >95% token compliance.

---

## What was changed in this session

- `.planning/UI-design.pen`:
  - Font families across all 56 audited top-level frames now reference `$font-sans` / `$font-mono` / `$font-serif`. Stray `Inter` removed.
  - `SigW6` (WF-01 First-launch) inner fills/strokes/text colors now reference `$bg-deep`, `$accent`, `$fg-primary`, `$fg-secondary`, `$fg-tertiary`, `$border-strong`.
- `.planning/UI-design-review.md`: this report.

No visual regressions. Both hero shells (5bie9 / QbIOz) and a sample wireframe (yzeGC) verified pixel-faithful to pre-edit baseline.
