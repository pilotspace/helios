/**
 * ApprovalRenderer — Dispatcher for permission cascade UI (AGT-11).
 *
 * Reads from agent-store approvalQueue and renders the correct UI
 * component per tier:
 * - "auto": nothing (silent execution, tool runs without UI)
 * - "default": <ApprovalCard /> inline below chat flow (non-blocking)
 * - "critical": <CriticalApprovalModal /> blocking modal (focus-trapping)
 *
 * Rendering rules per UI-SPEC §7:
 * - Multiple DEFAULT cards can render inline simultaneously.
 * - Only one CRITICAL modal at a time. If multiple CRITICAL requests queue,
 *   show them sequentially (first CRITICAL in queue is shown).
 *
 * Key links (plan §key_links):
 * - Reads: useAgentStore.approvalQueue
 * - Writes: useAgentStore.resolveApproval + IPC commands.submitApproval
 */

import type { ApprovalTier, ApprovalDecision } from "@/types/agent";
import { useAgentStore } from "@/stores/agent-store";
import { ApprovalCard } from "./ApprovalCard";
import { CriticalApprovalModal } from "./CriticalApprovalModal";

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
// IPC: submitApproval (best-effort, not in auto-generated bindings yet)
// ---------------------------------------------------------------------------

/**
 * Fire-and-forget IPC call for submit_approval.
 * Shared with ApprovalCard — mirrors the same pattern.
 */
async function ipcSubmitApproval(
  requestId: string,
  decision: string,
): Promise<void> {
  try {
    const tauri = await import("@tauri-apps/api/core").catch(() => null);
    if (!tauri) return;
    await tauri.invoke("submit_approval", { requestId, toolName: "", decision });
  } catch (err) {
    console.warn("[ApprovalRenderer] submit_approval IPC error:", err);
  }
}

// ---------------------------------------------------------------------------
// ApprovalRenderer component
// ---------------------------------------------------------------------------

/**
 * Renders approval UI for all pending approval requests in the queue.
 *
 * Place this component once near the root of the chat view so it can
 * intercept the full viewport for CRITICAL modal backdrop.
 *
 * Example usage:
 * ```tsx
 * // In ChatView or similar:
 * <ApprovalRenderer />
 * ```
 */
export function ApprovalRenderer() {
  const approvalQueue = useAgentStore((s) => s.approvalQueue);
  const resolveApproval = useAgentStore((s) => s.resolveApproval);

  /** Shared resolve handler: updates store + fires IPC. */
  const handleResolve = (
    requestId: string,
    decision: ApprovalDecision,
  ) => {
    // Update store (removes from queue)
    resolveApproval(requestId, decision);
    // Fire IPC best-effort
    void ipcSubmitApproval(requestId, decision);
  };

  if (approvalQueue.length === 0) {
    return null;
  }

  // Split queue by tier
  const defaultRequests = approvalQueue.filter((r) => r.tier === "default");
  const criticalRequests = approvalQueue.filter((r) => r.tier === "critical");
  // AUTO tier: intentionally excluded — no UI rendered (UI-SPEC §7)

  // Only the first CRITICAL request is shown at a time (sequential per spec)
  const activeCritical = criticalRequests[0];

  return (
    <>
      {/* DEFAULT tier: all pending requests rendered inline simultaneously */}
      {defaultRequests.map((request) => (
        <ApprovalCard
          key={request.requestId}
          request={request}
          onResolve={handleResolve}
        />
      ))}

      {/* CRITICAL tier: one modal at a time, sequential */}
      {activeCritical && (
        <CriticalApprovalModal
          key={activeCritical.requestId}
          request={activeCritical}
          onResolve={handleResolve}
        />
      )}
    </>
  );
}
