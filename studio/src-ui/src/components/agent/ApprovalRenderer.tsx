/**
 * ApprovalRenderer — Dispatcher for permission cascade UI (AGT-11).
 *
 * Reads from agent-store approvalQueue and renders the correct UI
 * component per tier:
 * - "auto": nothing (silent execution)
 * - "default": <ApprovalCard /> inline
 * - "critical": <CriticalApprovalModal /> blocking
 *
 * Stub: will be fully implemented in Task 2.
 * This file exists to allow Task 1 test imports to resolve.
 */

import type { ApprovalTier } from "@/types/agent";

// ---------------------------------------------------------------------------
// Pure helper: routeApprovalTier
// ---------------------------------------------------------------------------

/**
 * Pure function mapping approval tier to UI component type.
 * Extracted for TDD testing without React DOM.
 *
 * @param tier - The approval tier from the request.
 * @returns "none" | "card" | "modal"
 */
export function routeApprovalTier(
  tier: ApprovalTier,
): "none" | "card" | "modal" {
  switch (tier) {
    case "auto":
      return "none";
    case "default":
      return "card";
    case "critical":
      return "modal";
  }
}

// ---------------------------------------------------------------------------
// ApprovalRenderer component — full implementation (Task 2)
// ---------------------------------------------------------------------------

/**
 * Renders approval UI for all pending approval requests in the queue.
 *
 * - AUTO tier: renders nothing (silent)
 * - DEFAULT tier: renders ApprovalCard inline
 * - CRITICAL tier: renders CriticalApprovalModal (one at a time, sequential)
 */
export function ApprovalRenderer() {
  // Full implementation in Task 2 GREEN phase
  return null;
}
