/**
 * CriticalApprovalModal — Blocking modal for CRITICAL tier tool approval (AGT-11).
 *
 * UI-SPEC §7 CRITICAL tier:
 * - Modal overlay: --bg-deep at 70% alpha backdrop
 * - Modal card: --bg-raised surface, 480px max-width, 24px padding, 16px radius
 * - Left border: 8px #D96565 (error red — triangle tier)
 * - Header: Operation name (20px/600) + ▲ CRITICAL badge (red)
 * - Auto-reject countdown: "Auto-rejecting in M:SS…" in 11px Geist Mono
 *   - Amber (#E0B050) normally, red (#D96565) in final 60s
 * - Actions: "Allow destructive action" (red fill) + "Reject" (default focus)
 *
 * Security constraints (T-10-19, T-10-20):
 * - Enter key = Reject (NEVER allow). Only explicit click on "Allow destructive action" confirms.
 * - Escape = Reject and close.
 * - No "Always allow" option — CRITICAL tools cannot be permanently auto-approved.
 * - 5-minute countdown auto-rejects when it reaches 0.
 *
 * Accessibility:
 * - Focus trap: Dialog traps focus to modal content.
 * - First focusable element is the "Reject" button.
 * - Escape closes and rejects.
 */

import { useEffect, useRef, useState } from "react";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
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
 * - text: "M:SS" format string
 * - isUrgent: true when <= 60s remain (color changes #E0B050 -> #D96565 per UI-SPEC §7)
 * - expired: true when deadline has passed (triggers auto-reject)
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
  // isUrgent when <= 60s remain
  const isUrgent = remainingMs <= 60_000;

  return { text, isUrgent, expired: false };
}

// ---------------------------------------------------------------------------
// IPC: submitApproval (best-effort, not yet in auto-generated bindings)
// ---------------------------------------------------------------------------

/**
 * Fire-and-forget IPC call for submit_approval.
 * Uses dynamic import to avoid errors in test/SSR environments.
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
    console.warn("[CriticalApprovalModal] submit_approval IPC error:", err);
  }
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
// CriticalApprovalModal component
// ---------------------------------------------------------------------------

/**
 * Blocking modal for CRITICAL tier tool approval.
 *
 * This modal MUST block the UI while awaiting the user's decision.
 * The only ways to dismiss:
 * 1. Click "Allow destructive action" (mouse only — keyboard cannot trigger this)
 * 2. Click "Reject" or press Enter/Escape (keyboard-safe default)
 * 3. Countdown reaching 0 (auto-reject)
 */
export function CriticalApprovalModal({
  request,
  onResolve,
}: CriticalApprovalModalProps) {
  const rejectButtonRef = useRef<HTMLButtonElement>(null);
  const [countdown, setCountdown] = useState(() =>
    formatCountdown(request.deadlineAt ?? Date.now() + 300_000, Date.now()),
  );

  const handleDecision = async (decision: ApprovalDecision) => {
    await ipcSubmitApproval(request.requestId, decision);
    onResolve(request.requestId, decision);
  };

  // Countdown timer: ticks every second, auto-rejects on expiry
  useEffect(() => {
    const deadlineAt = request.deadlineAt ?? Date.now() + 300_000;

    const tick = () => {
      const result = formatCountdown(deadlineAt, Date.now());
      setCountdown(result);
      if (result.expired) {
        clearInterval(interval);
        void ipcSubmitApproval(request.requestId, "deny");
        onResolve(request.requestId, "deny");
      }
    };

    // Run immediately so initial state is correct
    tick();
    const interval = setInterval(tick, 1000);
    return () => clearInterval(interval);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request.requestId, request.deadlineAt]);

  // Keyboard: Enter = Reject (T-10-19 mitigation — prevent accidental approval)
  // Escape handled by Dialog primitive (maps to Reject via onEscapeKeyDown)
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Enter") {
        e.preventDefault();
        e.stopPropagation();
        void handleDecision("deny");
      }
    };
    document.addEventListener("keydown", handler, true);
    return () => document.removeEventListener("keydown", handler, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request.requestId]);

  // Auto-focus Reject button when modal opens
  useEffect(() => {
    const timer = setTimeout(() => {
      rejectButtonRef.current?.focus();
    }, 50);
    return () => clearTimeout(timer);
  }, []);

  const countdownColor = countdown.isUrgent ? "#D96565" : "#E0B050";

  return (
    <Dialog
      open={true}
      onOpenChange={(open) => {
        // Closing via X or outside-click = Reject
        if (!open) {
          void handleDecision("deny");
        }
      }}
    >
      <DialogContent
        showCloseButton={false}
        // Escape key = Reject (via onEscapeKeyDown)
        onEscapeKeyDown={(e) => {
          e.preventDefault();
          void handleDecision("deny");
        }}
        // Prevent closing by clicking outside — user must explicitly decide
        onInteractOutside={(e) => {
          e.preventDefault();
        }}
        style={{
          background: "var(--color-bg-raised, #24211E)",
          maxWidth: "480px",
          padding: "24px",
          borderRadius: "16px",
          borderLeft: "8px solid #D96565",
          border: "1px solid var(--color-border-strong, #3A3633)",
          borderLeftWidth: "8px",
          borderLeftColor: "#D96565",
        }}
        // Override default sm:max-w-lg with our 480px spec
        className="sm:max-w-[480px]"
      >
        <DialogHeader>
          {/* Header: Operation name (20px/600) + triangle CRITICAL badge */}
          <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
            {/* Triangle badge — shape encoding per UI-SPEC §7 (SET-09 colorblind safety) */}
            <span
              aria-hidden="true"
              style={{
                color: "#D96565",
                fontSize: "14px",
                lineHeight: 1,
              }}
            >
              ▲
            </span>
            <span
              style={{
                fontSize: "11px",
                fontFamily: "var(--font-mono, 'Geist Mono Variable', monospace)",
                color: "#D96565",
                textTransform: "uppercase",
                letterSpacing: "0.05em",
              }}
            >
              CRITICAL
            </span>
          </div>

          <DialogTitle
            style={{
              fontSize: "20px",
              fontWeight: 600,
              color: "var(--color-fg-primary, #F5F1EB)",
              lineHeight: 1.3,
            }}
          >
            {request.toolName}
          </DialogTitle>

          <DialogDescription
            style={{
              color: "var(--color-fg-secondary, #A8A29A)",
              fontSize: "14px",
            }}
          >
            {request.description}
          </DialogDescription>
        </DialogHeader>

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
              color: "var(--color-fg-secondary, #A8A29A)",
              whiteSpace: "pre-wrap",
              wordBreak: "break-all",
              margin: "0",
            }}
          >
            {request.toolArgs}
          </pre>
        )}

        {/* Auto-reject countdown: "Auto-rejecting in M:SS…" (UI-SPEC §7) */}
        <p
          style={{
            fontFamily: "var(--font-mono, 'Geist Mono Variable', monospace)",
            fontSize: "11px",
            color: countdownColor,
            margin: "0",
            transition: "color 300ms",
          }}
        >
          Auto-rejecting in {countdown.text}…
        </p>

        <DialogFooter
          style={{
            display: "flex",
            flexDirection: "row",
            gap: "8px",
            justifyContent: "flex-end",
          }}
        >
          {/* "Reject" — keyboard default focus, Enter triggers this */}
          <Button
            ref={rejectButtonRef}
            variant="outline"
            size="default"
            onClick={() => void handleDecision("deny")}
            style={{
              borderColor: "var(--color-border-subtle, #2A2724)",
              color: "var(--color-fg-primary, #F5F1EB)",
            }}
          >
            Reject
          </Button>

          {/* "Allow destructive action" — red fill, mouse-only (no Enter trigger due to global handler) */}
          <Button
            variant="destructive"
            size="default"
            onClick={() => void handleDecision("allow")}
            style={{
              background: "#D96565",
              color: "#fff",
              borderColor: "transparent",
            }}
            // tabIndex={-1} would make it keyboard-inaccessible — keep accessible
            // but Enter key is globally intercepted to Reject (T-10-19)
          >
            Allow destructive action
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
