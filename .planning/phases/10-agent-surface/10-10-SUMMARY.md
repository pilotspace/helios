---
phase: 10-agent-surface
plan: 10
subsystem: agent-surface-ui
tags: [approval, permission-cascade, agt-11, security-ui, tdd]
dependency_graph:
  requires: [10-02, 10-04, 10-05]
  provides: [AGT-11-ui]
  affects: [chat-view, agent-surface]
tech_stack:
  added: []
  patterns:
    - pure-helper-extraction for TDD (resolveApproval, formatCountdown, routeApprovalTier)
    - dynamic Tauri invoke import (best-effort IPC for non-specta commands)
    - non-focus-stealing keydown listener with input/textarea guard
key_files:
  created:
    - studio/src-ui/src/components/agent/ApprovalCard.tsx
    - studio/src-ui/src/components/agent/CriticalApprovalModal.tsx
    - studio/src-ui/src/components/agent/ApprovalRenderer.tsx
    - studio/src-ui/src/components/agent/__tests__/approval.test.ts
  modified: []
decisions:
  - "submitApproval not in auto-generated bindings.ts — used dynamic tauri.invoke() best-effort pattern matching PermissionModePill precedent"
  - "Task 1 and Task 2 test files share approval.test.ts — stub files created in Task 1 GREEN to unblock imports; replaced with full implementations in Task 2"
  - "CriticalApprovalModal Enter=Reject enforced via capture-phase keydown listener (document level) to intercept before any focusable element handlers"
  - "routeApprovalTier() pure helper exported for testability; ApprovalRenderer itself reads from store"
metrics:
  duration: "~5 minutes"
  completed: "2026-04-26"
  tasks_completed: 2
  tasks_total: 2
  files_created: 4
  files_modified: 0
---

# Phase 10 Plan 10: Permission Cascade UI Summary

**One-liner:** 3-tier approval cascade (AUTO/DEFAULT/CRITICAL) with Enter=Reject safety on destructive modals, inline non-blocking cards for default tools, and TDD-verified pure helpers.

---

## Tasks Completed

| Task | Name | Commit | Key Files |
|------|------|--------|-----------|
| RED | TDD failing tests for approval cascade | 4f37801 | `__tests__/approval.test.ts` (11 tests, all failing) |
| 1 GREEN | ApprovalCard for DEFAULT tier | e5b1bf4 | `ApprovalCard.tsx`, `CriticalApprovalModal.tsx` (stub), `ApprovalRenderer.tsx` (stub) |
| 2 GREEN | CriticalApprovalModal + ApprovalRenderer | 55ea93b | `CriticalApprovalModal.tsx` (full), `ApprovalRenderer.tsx` (full) |

---

## What Was Built

### ApprovalCard (DEFAULT tier)
- Inline card (never modal) — `role="dialog"` non-modal, does not focus-steal
- 4px `#E0B050` amber left-border, `--bg-raised` background, 16px padding, 12px radius
- Diamond (◆) tier badge with shape+color encoding (SET-09 colorblind safety)
- Three action buttons per UI-SPEC §7: "Allow this session" (primary), "Always allow" (secondary), "Deny" (ghost)
- Keyboard shortcuts: `Enter` = Allow this session, `A`/`a` = Always allow, `D`/`d` = Deny
- Guard: keydown listener skips `INPUT`, `TEXTAREA`, and `contenteditable` targets so user can type in composer
- `resolveApproval(requestId, decision, submitApprovalFn)` exported as pure helper for TDD

### CriticalApprovalModal (CRITICAL tier)
- Blocking `Dialog` (Radix via shadcn) — focus-traps to modal content
- 8px `#D96565` red left-border, 480px max-width, 24px padding, 16px radius
- Triangle (▲) CRITICAL badge with shape+color encoding
- Auto-reject countdown: `Auto-rejecting in M:SS…` in Geist Mono 11px
  - Amber `#E0B050` → red `#D96565` transition at ≤60s remaining
  - `setInterval(1000)` ticking from `deadlineAt`; fires `deny` on expiry
- **T-10-19 mitigation**: `Enter` key intercepted in capture phase at document level → always maps to Reject
- **T-10-20 mitigation**: No "Always allow" rendered
- `Escape` via `onEscapeKeyDown` → Reject
- Click outside disabled via `onInteractOutside` preventDefault
- "Reject" button auto-focused (`rejectButtonRef + setTimeout(50)`)
- "Allow destructive action" explicit label (never "Allow" or "Confirm")
- `formatCountdown(deadlineAt, now)` exported as pure helper for TDD

### ApprovalRenderer (dispatcher)
- Reads `approvalQueue` from `useAgentStore`
- AUTO tier → renders nothing (silent execution)
- DEFAULT tier → all pending `ApprovalCard`s rendered simultaneously inline
- CRITICAL tier → one `CriticalApprovalModal` at a time (first in queue), sequential
- `routeApprovalTier(tier)` exported as pure helper: `auto→"none"`, `default→"card"`, `critical→"modal"`
- Shared `handleResolve` calls `resolveApproval` (store) + `ipcSubmitApproval` (best-effort IPC)

---

## Deviations from Plan

### Auto-fixed Issues

**1. [Rule 3 - Blocking] submitApproval not in auto-generated bindings.ts**
- **Found during:** Task 1 implementation
- **Issue:** `commands.submitApproval` referenced in plan does not exist in `studio/src-ui/src/ipc/bindings.ts` (specta bindings not regenerated after 10-05 added `submit_approval` to Rust)
- **Fix:** Used `dynamic import("@tauri-apps/api/core").invoke("submit_approval", ...)` pattern matching the precedent in `PermissionModePill.tsx` — best-effort fire-and-forget with `console.warn` on failure
- **Files modified:** `ApprovalCard.tsx`, `CriticalApprovalModal.tsx`, `ApprovalRenderer.tsx`
- **Commit:** e5b1bf4

**2. [Rule 3 - Blocking] Shared test file imports both Task 1 and Task 2 modules**
- **Found during:** Task 1 RED phase
- **Issue:** `approval.test.ts` imports `ApprovalCard`, `CriticalApprovalModal`, and `ApprovalRenderer` in one file; missing Task 2 modules caused test runner module resolution failure
- **Fix:** Created stub files for Task 2 modules in Task 1 GREEN commit (with pure helpers already implemented), then replaced stubs with full implementations in Task 2 GREEN commit
- **Files modified:** `CriticalApprovalModal.tsx`, `ApprovalRenderer.tsx`
- **Commit:** e5b1bf4 (stubs), 55ea93b (full)

---

## Threat Mitigations Verified

| Threat ID | Category | Mitigation Implemented |
|-----------|----------|----------------------|
| T-10-19 | Elevation of Privilege | Enter key capture-phase listener in CriticalApprovalModal → always Reject |
| T-10-20 | Elevation of Privilege | No "Always allow" option rendered in CriticalApprovalModal |
| T-10-21 | Denial of Service | Accepted — countdown is UI convenience; backend enforces deadline independently |

---

## Known Stubs

None. All components are fully implemented. The IPC call uses a dynamic invoke pattern (not stubs) because specta bindings regeneration is a backend task outside this plan's scope.

**Deferred items log:** `.planning/phases/10-agent-surface/deferred-items.md` — specta bindings regeneration for `submit_approval` should be done when `cargo test -p helios-studio` is next run.

---

## Threat Flags

None. All new network surface (IPC `submit_approval`) was pre-existing from plan 10-05. No new trust boundaries introduced.

---

## Self-Check

```bash
[ -f "studio/src-ui/src/components/agent/ApprovalCard.tsx" ] && echo "FOUND" || echo "MISSING"
[ -f "studio/src-ui/src/components/agent/CriticalApprovalModal.tsx" ] && echo "FOUND" || echo "MISSING"
[ -f "studio/src-ui/src/components/agent/ApprovalRenderer.tsx" ] && echo "FOUND" || echo "MISSING"
[ -f "studio/src-ui/src/components/agent/__tests__/approval.test.ts" ] && echo "FOUND" || echo "MISSING"
```

## Self-Check: PASSED

All created files exist. All commits verified in git log:
- `4f37801` test(10-10): add failing tests for approval card and cascade UI
- `e5b1bf4` feat(10-10): implement ApprovalCard for DEFAULT tier approval (AGT-11)
- `55ea93b` feat(10-10): implement CriticalApprovalModal + ApprovalRenderer (AGT-11)

Test results: 11/11 PASS. TypeScript: 0 new errors (2 pre-existing in unrelated files).
