/**
 * ErrorBanner -- runtime error display for artifact preview renderers.
 *
 * Shows a red-border banner with error details and actionable CTAs:
 * - "Fix with Helios" (always) -- pre-fills composer with stack trace
 * - "Revert to last working version" (optional) -- only when onRevert provided
 *
 * UI-SPEC: 2px solid --error border around preview region, banner at top
 * with --error at 15% alpha background, 12px radius, 16px padding,
 * 200ms slide-down appear animation.
 */
import { useState } from "react";
import { AlertCircle } from "lucide-react";

/** Maximum visible lines in collapsed stack trace. */
const MAX_COLLAPSED_LINES = 5;

interface ErrorBannerProps {
  /** Error message or stack trace string. */
  error: string;
  /** Artifact kind name (e.g. "html", "react", "svg", "mermaid"). */
  kind: string;
  /** Callback for "Fix with Helios" CTA. Pre-fills composer with stack trace. */
  onFix: () => void;
  /** Optional callback for "Revert to last working version". Only shown when provided. */
  onRevert?: () => void;
}

/**
 * Inline error banner displayed at top of the preview region when a runtime
 * error occurs. Includes collapsed stack trace and action buttons.
 */
export function ErrorBanner({ error, kind, onFix, onRevert }: ErrorBannerProps) {
  const [expanded, setExpanded] = useState(false);

  const errorLines = error.split("\n");
  const isLong = errorLines.length > MAX_COLLAPSED_LINES;
  const displayedError = expanded
    ? error
    : errorLines.slice(0, MAX_COLLAPSED_LINES).join("\n");

  return (
    <div
      data-testid="error-banner"
      style={{
        border: "2px solid var(--color-error, #D96565)",
        borderRadius: "12px",
        padding: "16px",
        backgroundColor: "color-mix(in srgb, var(--color-error, #D96565) 15%, transparent)",
        animation: "error-banner-slide-down 200ms cubic-bezier(0.22, 1, 0.36, 1) forwards",
      }}
    >
      {/* Header row: icon + error type */}
      <div className="flex items-center gap-2 mb-2">
        <AlertCircle
          size={16}
          style={{ color: "var(--color-error, #D96565)", flexShrink: 0 }}
        />
        <span
          className="font-semibold"
          style={{
            fontFamily: "var(--font-sans, 'Geist Sans', system-ui, sans-serif)",
            fontSize: "13px",
            fontWeight: 600,
            color: "var(--color-fg-primary, #F5F1EB)",
          }}
        >
          An error occurred in {kind} preview
        </span>
      </div>

      {/* Stack trace (collapsed by default) */}
      <pre
        className="whitespace-pre-wrap break-words"
        style={{
          fontFamily: "var(--font-mono, 'Geist Mono', ui-monospace, monospace)",
          fontSize: "12px",
          lineHeight: 1.5,
          color: "var(--color-fg-secondary, #A8A29A)",
          margin: 0,
          marginBottom: "12px",
          maxHeight: expanded ? "none" : `${MAX_COLLAPSED_LINES * 18}px`,
          overflow: "hidden",
        }}
      >
        {displayedError}
      </pre>

      {/* "Show more" toggle for long traces */}
      {isLong && (
        <button
          type="button"
          onClick={() => setExpanded((prev) => !prev)}
          className="cursor-pointer"
          style={{
            background: "none",
            border: "none",
            padding: 0,
            fontFamily: "var(--font-mono, 'Geist Mono', ui-monospace, monospace)",
            fontSize: "12px",
            color: "var(--color-fg-secondary, #A8A29A)",
            textDecoration: "underline",
            marginBottom: "12px",
            display: "block",
          }}
        >
          {expanded ? "Show less" : "Show more"}
        </button>
      )}

      {/* Action buttons */}
      <div className="flex items-center gap-2">
        {/* "Fix with Helios" -- accent-fill 28px button */}
        <button
          type="button"
          onClick={onFix}
          className="cursor-pointer select-none"
          style={{
            height: "28px",
            padding: "0 12px",
            borderRadius: "6px",
            border: "none",
            backgroundColor: "var(--color-accent, #E8833A)",
            color: "#FFFFFF",
            fontFamily: "var(--font-sans, 'Geist Sans', system-ui, sans-serif)",
            fontSize: "13px",
            fontWeight: 450,
            lineHeight: "28px",
          }}
        >
          Fix with Helios
        </button>

        {/* "Revert to last working version" -- ghost 28px button (optional) */}
        {onRevert != null && (
          <button
            type="button"
            onClick={onRevert}
            className="cursor-pointer select-none"
            style={{
              height: "28px",
              padding: "0 12px",
              borderRadius: "6px",
              border: "1px solid var(--color-border-subtle, #2A2724)",
              backgroundColor: "transparent",
              color: "var(--color-fg-secondary, #A8A29A)",
              fontFamily: "var(--font-sans, 'Geist Sans', system-ui, sans-serif)",
              fontSize: "13px",
              fontWeight: 450,
              lineHeight: "26px",
            }}
          >
            Revert to last working version
          </button>
        )}
      </div>
    </div>
  );
}

export default ErrorBanner;
