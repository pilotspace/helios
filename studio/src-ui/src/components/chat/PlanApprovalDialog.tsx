/**
 * PlanApprovalDialog — inline plan approval card (AGT-02).
 *
 * Appears anchored below a plan artifact message in chat when the agent
 * produces a plan in Plan mode. Never modal — always inline.
 *
 * Four options per UI-SPEC §2 Copywriting Contract:
 * 1. "Yes, auto-accept edits"     — Primary (accent fill)
 * 2. "Yes, manually approve each" — Secondary (border only)
 * 3. "No, refine the plan"        — Secondary (border only) — DEFAULT FOCUS
 * 4. "Tell agent what to change"  — Tertiary (text-only)
 *
 * Keyboard behavior:
 * - Default focus: option 3 (autoFocus, the safest non-destructive action)
 * - Tab navigates between options
 * - Enter on default = refine (option 3)
 * - Escape = dismiss without action (onDismiss)
 *
 * Layout: 16px padding, 12px radius, 1px border --border-subtle, max-width 720px
 * Fade-in animation: 200ms easeOutQuint per Motion Contracts.
 */
import { useEffect, useRef, useCallback } from "react";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** Option indices exactly matching the four plan approval options. */
export type PlanApprovalOption = 1 | 2 | 3 | 4;

export interface PlanApprovalDialogProps {
  /** Called when the user selects an option (1–4). */
  onApprove: (option: PlanApprovalOption) => void;
  /** Whether the dialog is currently visible. */
  visible: boolean;
  /** Called when the user dismisses without selecting (Escape key). */
  onDismiss?: () => void;
}

// ---------------------------------------------------------------------------
// Option button styles (per UI-SPEC §2)
// ---------------------------------------------------------------------------

const primaryStyle: React.CSSProperties = {
  background: "var(--color-accent, #E8833A)",
  color: "#FFFFFF",
  border: "1px solid transparent",
  borderRadius: "6px",
  padding: "8px 14px",
  fontSize: "14px",
  fontFamily: "var(--font-sans)",
  fontWeight: 450,
  lineHeight: 1.45,
  cursor: "pointer",
  textAlign: "left",
  width: "100%",
  transition: "opacity 120ms ease",
};

const secondaryStyle: React.CSSProperties = {
  background: "transparent",
  color: "var(--color-fg-primary)",
  border: "1px solid var(--color-border-strong, #3A3633)",
  borderRadius: "6px",
  padding: "8px 14px",
  fontSize: "14px",
  fontFamily: "var(--font-sans)",
  fontWeight: 450,
  lineHeight: 1.45,
  cursor: "pointer",
  textAlign: "left",
  width: "100%",
  transition: "background 120ms ease, border-color 120ms ease",
};

const tertiaryStyle: React.CSSProperties = {
  background: "transparent",
  color: "var(--color-fg-secondary)",
  border: "none",
  borderRadius: "6px",
  padding: "8px 14px",
  fontSize: "14px",
  fontFamily: "var(--font-sans)",
  fontWeight: 400,
  lineHeight: 1.45,
  cursor: "pointer",
  textAlign: "left",
  width: "100%",
  transition: "color 120ms ease",
};

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function PlanApprovalDialog({
  onApprove,
  visible,
  onDismiss,
}: PlanApprovalDialogProps) {
  /** Ref to option 3 for autoFocus on mount/visible change. */
  const defaultFocusRef = useRef<HTMLButtonElement>(null);

  // Set focus to option 3 when dialog becomes visible
  useEffect(() => {
    if (visible && defaultFocusRef.current) {
      // Defer to ensure DOM is painted
      const raf = requestAnimationFrame(() => {
        defaultFocusRef.current?.focus();
      });
      return () => cancelAnimationFrame(raf);
    }
  }, [visible]);

  // Escape key dismisses without action
  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onDismiss?.();
      }
    },
    [onDismiss],
  );

  if (!visible) return null;

  return (
    <div
      role="group"
      aria-label="Plan approval options"
      onKeyDown={handleKeyDown}
      style={{
        // Layout: 16px padding, 12px radius, 1px border --border-subtle, max 720px
        padding: "16px",
        borderRadius: "12px",
        border: "1px solid var(--color-border-subtle, #2A2724)",
        maxWidth: "720px",
        background: "var(--color-bg-secondary, #1A1816)",
        // Motion: fade-in 200ms easeOutQuint per spec
        animation: "planApprovalFadeIn 200ms cubic-bezier(0.22, 1, 0.36, 1) forwards",
      }}
    >
      {/* Header */}
      <p
        style={{
          fontSize: "14px",
          fontWeight: 450,
          lineHeight: 1.45,
          color: "var(--color-fg-primary)",
          fontFamily: "var(--font-sans)",
          margin: 0,
          marginBottom: "12px",
        }}
      >
        Plan ready. How do you want to proceed?
      </p>

      {/* Options — vertical stack with 8px gap */}
      <div
        style={{
          display: "flex",
          flexDirection: "column",
          gap: "8px",
        }}
      >
        {/* Option 1 — Primary: accent fill */}
        <button
          type="button"
          style={primaryStyle}
          onClick={() => onApprove(1)}
          onMouseEnter={(e) => {
            (e.currentTarget as HTMLButtonElement).style.opacity = "0.88";
          }}
          onMouseLeave={(e) => {
            (e.currentTarget as HTMLButtonElement).style.opacity = "1";
          }}
          aria-label="Yes, auto-accept edits. Activates Accept-edits mode and runs immediately."
        >
          Yes, auto-accept edits
        </button>

        {/* Option 2 — Secondary: border only */}
        <button
          type="button"
          style={secondaryStyle}
          onClick={() => onApprove(2)}
          onMouseEnter={(e) => {
            (e.currentTarget as HTMLButtonElement).style.background =
              "var(--color-bg-raised, #24211E)";
          }}
          onMouseLeave={(e) => {
            (e.currentTarget as HTMLButtonElement).style.background = "transparent";
          }}
          aria-label="Yes, manually approve each. Stays in Plan mode, approves each step inline."
        >
          Yes, manually approve each
        </button>

        {/* Option 3 — Secondary: border only, DEFAULT FOCUS */}
        <button
          ref={defaultFocusRef}
          type="button"
          style={secondaryStyle}
          onClick={() => onApprove(3)}
          onMouseEnter={(e) => {
            (e.currentTarget as HTMLButtonElement).style.background =
              "var(--color-bg-raised, #24211E)";
          }}
          onMouseLeave={(e) => {
            (e.currentTarget as HTMLButtonElement).style.background = "transparent";
          }}
          aria-label="No, refine the plan. Re-enters planner, plan artifact becomes editable. Default action."
        >
          No, refine the plan
        </button>

        {/* Option 4 — Tertiary: text-only */}
        <button
          type="button"
          style={tertiaryStyle}
          onClick={() => onApprove(4)}
          onMouseEnter={(e) => {
            (e.currentTarget as HTMLButtonElement).style.color =
              "var(--color-fg-primary)";
          }}
          onMouseLeave={(e) => {
            (e.currentTarget as HTMLButtonElement).style.color =
              "var(--color-fg-secondary)";
          }}
          aria-label="Tell agent what to change. Focuses composer with plan context pre-loaded."
        >
          Tell agent what to change
        </button>
      </div>

      {/* Keyframe animation injected via style tag — co-located with component */}
      <style>{`
        @keyframes planApprovalFadeIn {
          from { opacity: 0; transform: translateY(4px); }
          to   { opacity: 1; transform: translateY(0); }
        }
      `}</style>
    </div>
  );
}
