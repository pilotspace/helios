---
status: active
since: 2026-04-29
authority: PROJECT.md Key Decisions row "UI-SPEC.md is binding for every UI-touching plan"
---

# UI-SPEC Enforcement Convention (v1.0-alpha onward)

`.planning/UI-SPEC.md` (1735 lines, locked 2026-04-29) is the binding visual contract for Helios Studio v1.0. Without enforcement it rots. This document specifies the enforcement rules.

## 1. Plan-frontmatter rule

Every phase plan that touches UI MUST include a `**UI-SPEC**:` line in its `*-PLAN.md` listing the bound contract sections. Format:

```
**UI-SPEC**: §<N> [<topic>], §6 CL-<N> [<component>], §7 WF-<NN> [<flow>]
```

Examples (from re-laddered phases):

- Phase 14a: `**UI-SPEC**: §6 ProjectPicker composite, §7 WF-1 (open project flow), §2 design tokens`
- Phase 17b: `**UI-SPEC**: §6 CitationChip + MemoryChip composites, §7 WF-9 (memory inspector), §7 WF-13 (compaction toast)`

A plan with `**UI hint**: yes` and no `**UI-SPEC**:` line is rejected by review.

## 2. Token rule

- Every CSS color, spacing, radius, shadow, motion-duration value MUST resolve to a `--helios-*` CSS custom property OR a Tailwind alias that consumes a `--helios-*` var.
- Hardcoded hex literals (`#ABCDEF`, `rgb(...)`, etc.) in `.tsx` / `.css` / `.scss` are rejected.
- New tokens require a UI-SPEC §2 update first, in the same PR or a precursor PR.

## 3. Component rule

- Every reusable component implements one of the 20 contracts in UI-SPEC §6 (CL-1..CL-8 + 12 composites).
- Anatomy / props / states / events / a11y class / token bindings must match the §6 subsection.
- Bespoke components outside the §6 catalog require a §6 extension entry first.

## 4. Flow rule

- Every user-facing flow that crosses UI surfaces (compose → submit → stream, open-project → scaffold → first-chat, edit → diff → accept/reject, cross-session recall → citation chip → jump-to-source, etc.) maps to one of the 30 WF-XX flows in UI-SPEC §7.
- New flows require a §7 entry first, with a Mermaid diagram (`stateDiagram-v2` for branching, `flowchart LR` for linear, `sequenceDiagram` for engine↔UI).

## 5. Reconciliation rule

- Visual deviations from `.planning/UI-design.pen` are allowed but MUST be logged in UI-SPEC §8 Reconciliation with the rationale.
- Conflict-resolution direction is locked: `.pen` wins visual; blueprint wins behavior.
- Existing reconciliation entries (PermissionMode default, AAA dark-only, fg-tertiary AA fail, etc.) are authoritative until updated.

## 6. Accessibility rule

- WCAG 2.2 AA is enforced on every shipped component.
- AAA-aspirational on chat surface (MessageBubble, Composer, PhaseGroup) is **dark-mode only** per UI-SPEC §5 verbatim contrast audit.
- Honest-disclosure tokens with documented AA fails:
  - `fg-tertiary` (3.55 dark / 3.36 light) — restrict to ≥18pt large text or non-text decoration only.
  - `accent` and `agent-blue` (light-mode body text) — light-mode renders use `accent-fg` on `accent` background instead.
- New components MUST surface a `<a11y>` block in their UI-SPEC §6 entry.

## 7. Code-review enforcement (initial — alpha)

PR review checklist for any PR touching `studio/src-ui/` or `studio/src-tauri/services/event_*.rs`:

- [ ] `**UI-SPEC**:` line present in the linked phase plan's frontmatter (or the PR body links a §6/§7 entry directly for one-off changes).
- [ ] No hardcoded hex literals (visual scan + `rg '#[0-9a-fA-F]{3,8}\b' studio/src-ui/src --type-add 'tsx:*.tsx' -t tsx -t css` returns no new hits).
- [ ] No new bespoke component without a §6 entry.
- [ ] No new flow without a §7 entry.
- [ ] Reconciliation entry added if any visual deviation.

Reviewers reject PRs that fail any item without a same-PR UI-SPEC update.

## 8. xtask enforcement (deferred — v1.0-beta polish)

A future `cargo xtask check-ui-spec` target will:

1. Grep `studio/src-ui/src` for hardcoded hex / rgb / hsl literals; fail if any found.
2. Parse phase plans for `**UI hint**: yes` and assert `**UI-SPEC**:` line present.
3. Cross-check `**UI-SPEC**: §<N>` references resolve to actual UI-SPEC.md anchors.

This is **not** alpha-blocking. Code review covers the same surface during alpha; xtask automates it for beta onward.

## 9. Exemptions

- `studio/src-ui/src/styles/tokens.css` is the **only** file allowed to declare hex literals — that file IS the token source.
- Test fixtures (`*.test.tsx`, `__fixtures__/`) may use literal colors only when the test explicitly verifies token resolution (e.g., "after `--helios-accent` flips, computed style equals X").
- Third-party component libraries (Radix, shadcn/ui imports) are exempt at the import boundary; consumed in our own components, they MUST resolve all visual props via tokens.

## 10. Update process

- UI-SPEC.md is updated via the same 3-phase Skeleton→Annotate→Fill protocol that produced it (see `~/.claude/projects/-Users-tindang-workspaces-tind-repo-helios/memory/feedback_interview_then_fork.md`).
- §8 Reconciliation entries can be added inline by anyone in their PR.
- New §6 components or §7 flows require an UI-SPEC PR before the consuming code PR (or in the same PR with reviewer-visible diff).

## Related documents

- `.planning/UI-SPEC.md` — the contract itself
- `.planning/UI-design.pen` — visual ground truth
- `.planning/Helios_blueprint_v1.0_unified.md` §15 — UI architecture (behavioral contract)
- `~/.claude/projects/-Users-tindang-workspaces-tind-repo-helios/memory/project_helios_design_system.md` — design system locked memory
