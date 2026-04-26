/**
 * ApprovalCard — Inline approval card for DEFAULT tier tools (AGT-11).
 *
 * Renders an inline, non-blocking card in the chat flow when an agent tool
 * requires DEFAULT-tier approval. The card never focus-steals; the user
 * can continue typing in the composer while awaiting response.
 *
 * UI-SPEC §7 DEFAULT tier:
 * - Card: --bg-raised background, 16px padding, 12px radius
 * - Left border: 4px #E0B050 (warning amber — diamond tier)
 * - Header: Tool name (14px/600) + ◆ tier badge
 * - Body: Tool arguments in Geist Mono 11px, --bg-deep background
 * - Actions: "Allow this session" (primary) | "Always allow" (secondary) | "Deny" (tertiary)
 * - Keyboard: Enter = Allow this session, D = Deny, A = Always allow
 *
 * Security (T-10-19, T-10-20): DEFAULT tier only. CRITICAL tier is handled
 * by CriticalApprovalModal with Enter=Reject semantics.
 *
 * Accessibility: role="dialog" (non-modal), aria-labelledby tool name.
 * Does NOT trap focus — user can tab away to composer.
 */

import { useEffect, useRef } from "react";
import { Button } from "@/components/ui/button";
import type { ApprovalRequest, ApprovalDecision } from "@/types/agent";

// ---------------------------------------------------------------------------
// Pure helper: resolveApproval
// ---------------------------------------------------------------------------

/**
 * Pure function that calls the submitApproval IPC and resolves the approval.
 * Extracted from the component for TDD testing without React DOM.
 *
 * @param requestId  - The approval request identifier.
 * @param decision   - The user's approval decision.
 * @param submitApprovalFn - The IPC submit function (testable via mock).
 */
export async function resolveApproval(
  requestId: string,
  decision: ApprovalDecision,
  submitApprovalFn: (requestId: string, decision: string) => Promise<void>,
): Promise<void> {
  await submitApprovalFn(requestId, decision);
}

// ---------------------------------------------------------------------------
// IPC: submitApproval (best-effort, not yet in auto-generated bindings)
// ---------------------------------------------------------------------------

/**
 * Fire-and-forget IPC call for submit_approval.
 * Uses dynamic import to avoid errors in test/SSR environments.
 * Logs a warning on failure (IPC not yet in specta bindings — deferred to future plan).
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
    console.warn("[ApprovalCard] submit_approval IPC error:", err);
  }
}

// ---------------------------------------------------------------------------
// Component props
// ---------------------------------------------------------------------------

export interface ApprovalCardProps {
  /** The pending approval request from the agent store. */
  request: ApprovalRequest;
  /**
   * Called when the user makes a decision.
   * Triggers IPC submit + store queue removal.
   */
  onResolve: (requestId: string, decision: ApprovalDecision) => void;
}

// ---------------------------------------------------------------------------
// ApprovalCard component
// ---------------------------------------------------------------------------

/**
 * Inline approval card for DEFAULT tier tool approval.
 *
 * Appears below the last chat message. Does not focus-trap.
 * Keyboard shortcuts work document-wide (not focus-dependent):
 * - Enter = Allow this session
 * - D / d = Deny
 * - A / a = Always allow
 */
export function ApprovalCard({ request, onResolve }: ApprovalCardProps) {
  const cardRef = useRef<HTMLDivElement>(null);

  const handleDecision = async (decision: ApprovalDecision) => {
    await resolveApproval(request.requestId, decision, ipcSubmitApproval);
    onResolve(request.requestId, decision);
  };

  // Keyboard shortcut listener (non-focus-stealing)
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // Don't intercept if user is typing in an input or textarea
      const target = e.target as HTMLElement;
      if (
        target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.isContentEditable
      ) {
        return;
      }

      if (e.key === "Enter") {
        e.preventDefault();
        void handleDecision("allow-session");
      } else if (e.key === "d" || e.key === "D") {
        e.preventDefault();
        void handleDecision("deny");
      } else if (e.key === "a" || e.key === "A") {
        e.preventDefault();
        void handleDecision("always-allow");
      }
    };

    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request.requestId]);

  const cardId = `approval-card-${request.requestId}`;
  const titleId = `approval-title-${request.requestId}`;

  return (
    <div
      ref={cardRef}
      id={cardId}
      role="dialog"
      aria-modal={false}
      aria-labelledby={titleId}
      style={{
        background: "var(--color-bg-raised, #24211E)",
        padding: "16px",
        borderRadius: "12px",
        borderLeft: "4px solid #E0B050",
        border: "1px solid var(--color-border-subtle, #2A2724)",
        borderLeftWidth: "4px",
        borderLeftColor: "#E0B050",
        maxWidth: "720px",
        fontFamily: "var(--font-sans)",
      }}
    >
      {/* Header: Tool name + tier badge */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: "8px",
          marginBottom: "8px",
        }}
      >
        {/* Diamond badge — shape encoding per UI-SPEC §7 (SET-09 colorblind safety) */}
        <span
          aria-hidden="true"
          style={{
            color: "#E0B050",
            fontSize: "12px",
            lineHeight: 1,
            display: "inline-flex",
            alignItems: "center",
          }}
        >
          ◆
        </span>
        <span
          id={titleId}
          style={{
            fontSize: "14px",
            fontWeight: 600,
            color: "var(--color-fg-primary, #F5F1EB)",
          }}
        >
          {request.toolName}
        </span>
      </div>

      {/* Description */}
      {request.description && (
        <p
          style={{
            fontSize: "13px",
            color: "var(--color-fg-secondary, #A8A29A)",
            marginBottom: "8px",
            margin: "0 0 8px 0",
          }}
        >
          {request.description}
        </p>
      )}

      {/* Tool arguments (Geist Mono 11px, --bg-deep background) */}
      {request.toolArgs && (
        <pre
          style={{
            fontFamily: "var(--font-mono, 'Geist Mono Variable', monospace)",
            fontSize: "11px",
            background: "var(--color-bg-deep, #0F0E0D)",
            padding: "8px",
            borderRadius: "6px",
            overflowX: "auto",
            marginBottom: "12px",
            color: "var(--color-fg-secondary, #A8A29A)",
            whiteSpace: "pre-wrap",
            wordBreak: "break-all",
          }}
        >
          {request.toolArgs}
        </pre>
      )}

      {/* Action buttons */}
      <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
        {/* "Allow this session" — primary, accent fill. Keyboard: Enter */}
        <Button
          variant="default"
          size="sm"
          onClick={() => void handleDecision("allow-session")}
          style={{
            background: "var(--color-accent, #E8833A)",
            color: "#fff",
            borderColor: "transparent",
          }}
          title="Enter"
        >
          Allow this session
        </Button>

        {/* "Always allow" — secondary, border only. Keyboard: A */}
        <Button
          variant="outline"
          size="sm"
          onClick={() => void handleDecision("always-allow")}
          title="A"
        >
          Always allow
        </Button>

        {/* "Deny" — tertiary, text only. Keyboard: D */}
        <Button
          variant="ghost"
          size="sm"
          onClick={() => void handleDecision("deny")}
          style={{
            color: "var(--color-fg-secondary, #A8A29A)",
          }}
          title="D"
        >
          Deny
        </Button>
      </div>

      {/* Keyboard hint */}
      <p
        style={{
          fontSize: "11px",
          color: "var(--color-fg-tertiary, #6E6963)",
          marginTop: "8px",
          margin: "8px 0 0 0",
        }}
      >
        Enter = Allow this session · A = Always allow · D = Deny
      </p>
    </div>
  );
}
