/**
 * ContextualTip — contextual tooltip popover for progressive disclosure.
 *
 * Visual spec (13-UI-SPEC §Contextual tooltip rules):
 * - Shape: popover with arrow pointing to trigger element
 * - Size: 240px max-width
 * - Background: --bg-raised (#24211E dark / #F0EDE8 light)
 * - Border: 1px --border-subtle, border-radius 8px, padding 12px
 * - Title: 13px/600 Geist Sans; Body: 12px/400 --fg-secondary
 * - Dismiss: "Got it" button (12px/450 --fg-secondary), dismisses forever
 * - Animation: 150ms fade-in (easeOutQuint); reduced motion: instant appear
 *
 * ARIA:
 * - role="tooltip" on root
 * - id="tooltip-{id}" (linked via aria-describedby on trigger)
 * - Dismiss button: aria-label="Dismiss this tip forever"
 * - Keyboard: Escape key triggers onDismiss
 */
import type { TipId } from "@/lib/onboarding";

/** Props for ContextualTip component. */
export interface ContextualTipProps {
  /** The tip location identifier. Sets the id="tooltip-{id}" attribute. */
  id: TipId;
  /** Optional title shown above the body copy (13px/600). */
  title?: string;
  /** Main tip copy text (12px/400 --fg-secondary). */
  body: string;
  /** Called when the user dismisses the tip ("Got it" or Escape key). */
  onDismiss: () => void;
  /** Additional CSS class names. */
  className?: string;
}

/**
 * Contextual tooltip popover with dismiss button and keyboard support.
 *
 * The trigger element should set `aria-describedby="tooltip-{id}"` when this
 * component is visible.
 */
export function ContextualTip({
  id,
  title,
  body,
  onDismiss,
  className,
}: ContextualTipProps) {
  return (
    <>
      {/* CSS animation for fade-in */}
      <style>{`
        @keyframes contextualTipFadeIn {
          from { opacity: 0; }
          to   { opacity: 1; }
        }
        .contextual-tip {
          animation: contextualTipFadeIn 150ms cubic-bezier(0.22, 1, 0.36, 1) both;
        }
        @media (prefers-reduced-motion: reduce) {
          .contextual-tip {
            animation: none;
            opacity: 1;
          }
        }
        .contextual-tip::before {
          content: '';
          position: absolute;
          bottom: -6px;
          left: 50%;
          transform: translateX(-50%);
          border-left: 6px solid transparent;
          border-right: 6px solid transparent;
          border-top: 6px solid var(--bg-raised, #24211E);
        }
      `}</style>
      <div
        role="tooltip"
        id={`tooltip-${id}`}
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onDismiss();
          }
        }}
        className={`contextual-tip relative${className ? ` ${className}` : ""}`}
        style={{
          maxWidth: "240px",
          backgroundColor: "var(--bg-raised, #24211E)",
          border: "1px solid var(--border-subtle, #2A2724)",
          borderRadius: "8px",
          padding: "12px",
        }}
      >
        {title && (
          <p
            className="tip-title"
            style={{
              margin: "0 0 4px",
              fontSize: "13px",
              fontWeight: 600,
              lineHeight: 1.4,
              color: "var(--fg-primary, #F5F1EB)",
              fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
            }}
          >
            {title}
          </p>
        )}
        <p
          className="tip-body"
          style={{
            margin: "0 0 8px",
            fontSize: "12px",
            fontWeight: 400,
            lineHeight: 1.4,
            color: "var(--fg-secondary, #A8A29A)",
            fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
          }}
        >
          {body}
        </p>
        <button
          type="button"
          onClick={onDismiss}
          aria-label="Dismiss this tip forever"
          className="tip-dismiss"
          style={{
            background: "none",
            border: "none",
            padding: 0,
            fontSize: "12px",
            fontWeight: 450,
            lineHeight: 1.4,
            color: "var(--fg-secondary, #A8A29A)",
            cursor: "pointer",
            fontFamily: "var(--font-sans, Geist Sans, sans-serif)",
          }}
        >
          Got it
        </button>
      </div>
    </>
  );
}
