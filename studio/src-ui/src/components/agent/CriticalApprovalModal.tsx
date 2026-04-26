/**
 * CriticalApprovalModal — Blocking modal for CRITICAL tier tool approval (AGT-11).
 *
 * Stub: will be fully implemented in Task 2.
 * This file exists to allow Task 1 test imports to resolve.
 */

import type { ApprovalRequest, ApprovalDecision } from "@/types/agent";

// ---------------------------------------------------------------------------
// Pure helper: formatCountdown
// ---------------------------------------------------------------------------

/**
 * Pure function that computes the countdown display from a deadline timestamp.
 * Extracted for TDD testing without React DOM.
 *
 * @param deadlineAt - Unix ms when the auto-reject fires.
 * @param now        - Current time in Unix ms.
 * @returns { text: string, isUrgent: boolean, expired: boolean }
 *
 * isUrgent = true when <= 60s remain (switches color #E0B050 -> #D96565 per UI-SPEC §7).
 * expired = true when deadline has passed.
 */
export function formatCountdown(
  deadlineAt: number,
  now: number,
): { text: string; isUrgent: boolean; expired: boolean } {
  const remainingMs = deadlineAt - now;

  if (remainingMs <= 0) {
    return { text: "0:00", isUrgent: true, expired: true };
  }

  const totalSeconds = Math.ceil(remainingMs / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  const text = `${minutes}:${String(seconds).padStart(2, "0")}`;
  // isUrgent when <= 60s remain (60_000 ms)
  const isUrgent = remainingMs <= 60_000;

  return { text, isUrgent, expired: false };
}

// ---------------------------------------------------------------------------
// Component props
// ---------------------------------------------------------------------------

export interface CriticalApprovalModalProps {
  /** The pending CRITICAL approval request. */
  request: ApprovalRequest;
  /**
   * Called when the user makes a decision (Allow or Reject).
   * Also called with "deny" when the countdown expires.
   */
  onResolve: (requestId: string, decision: ApprovalDecision) => void;
}

// ---------------------------------------------------------------------------
// CriticalApprovalModal component — full implementation (Task 2)
// ---------------------------------------------------------------------------

/**
 * Blocking modal for CRITICAL tier tool approval.
 *
 * Key security constraints (T-10-19, T-10-20):
 * - Enter key = Reject (NEVER allow). Only explicit click confirms.
 * - Escape = Reject and close.
 * - No "Always allow" option on CRITICAL tier.
 * - 5-minute countdown auto-rejects.
 *
 * Focus trap: Dialog traps focus to modal. First focus on "Reject" button.
 */
export function CriticalApprovalModal({
  request: _request,
  onResolve: _onResolve,
}: CriticalApprovalModalProps) {
  // Full implementation in Task 2 GREEN phase
  return null;
}
