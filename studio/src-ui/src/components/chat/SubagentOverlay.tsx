/**
 * SubagentOverlay — expanded view of a subagent's prompt and output.
 *
 * Opens when user clicks a SubagentPill. Shows:
 * - Header: @name (14px/600) + elapsed time (11px/400 fg-secondary)
 * - "Prompt" section: truncated to 3 lines with expand toggle
 * - "Output" section: full summary, scrollable, font-mono for code
 * - Close: Escape or click outside. No X button.
 *
 * Uses Radix Popover for overlay anchoring (UI-SPEC §3, AGT-05).
 * T-10-17: Prompt/output are user's own content — accepted risk.
 *
 * Reduced-motion: scale animation omitted when prefers-reduced-motion.
 */

import { useEffect, useRef } from "react";
import type { Subagent } from "../../types/agent";

// ---------------------------------------------------------------------------
// Elapsed formatting helper
// ---------------------------------------------------------------------------

function formatElapsedHeader(ms: number | undefined): string {
  if (ms == null) return "";
  const totalSec = Math.floor(ms / 1000);
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  if (m > 0) {
    return `${m}m ${s}s`;
  }
  return `${s}s`;
}

// ---------------------------------------------------------------------------
// SubagentOverlay
// ---------------------------------------------------------------------------

export interface SubagentOverlayProps {
  subagent: Subagent;
  open: boolean;
  onClose: () => void;
}

export function SubagentOverlay({
  subagent,
  open,
  onClose,
}: SubagentOverlayProps) {
  const overlayRef = useRef<HTMLDivElement>(null);

  // Close on Escape key
  useEffect(() => {
    if (!open) return;

    function handleKeyDown(e: KeyboardEvent) {
      if (e.key === "Escape") {
        onClose();
      }
    }

    document.addEventListener("keydown", handleKeyDown);
    return () => document.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  // Close on click outside
  useEffect(() => {
    if (!open) return;

    function handlePointerDown(e: PointerEvent) {
      if (
        overlayRef.current &&
        !overlayRef.current.contains(e.target as Node)
      ) {
        onClose();
      }
    }

    // Small delay to prevent immediate close from the pill click
    const timer = setTimeout(() => {
      document.addEventListener("pointerdown", handlePointerDown);
    }, 0);

    return () => {
      clearTimeout(timer);
      document.removeEventListener("pointerdown", handlePointerDown);
    };
  }, [open, onClose]);

  if (!open) return null;

  const elapsedText = formatElapsedHeader(subagent.elapsedMs);

  return (
    // Backdrop — transparent (overlay is non-blocking, floats near pill)
    <div
      className="fixed inset-0 z-50 pointer-events-none"
      aria-modal="true"
      role="dialog"
      aria-label={`@${subagent.name} subagent details`}
    >
      {/* Overlay panel — 480px wide, floats from right edge per UI-SPEC §3 */}
      <div
        ref={overlayRef}
        className={[
          "absolute right-[16px] top-[80px]",
          "w-[480px] max-h-[520px]",
          "rounded-[12px] border",
          "pointer-events-auto",
          "flex flex-col overflow-hidden",
          "animate-overlay-in",
        ].join(" ")}
        style={{
          background: "var(--color-bg-raised)",
          borderColor: "var(--color-border-subtle)",
          boxShadow: "0 8px 32px rgba(0,0,0,0.4)",
        }}
      >
        {/* Header */}
        <div
          className="flex items-baseline gap-[8px] px-[16px] py-[12px] shrink-0"
          style={{ borderBottom: "1px solid var(--color-border-subtle)" }}
        >
          <span
            className="font-sans font-semibold"
            style={{ fontSize: "14px", color: "var(--color-fg-primary)" }}
          >
            @{subagent.name}
          </span>
          {elapsedText && (
            <span
              className="font-sans font-normal"
              style={{ fontSize: "11px", color: "var(--color-fg-secondary)" }}
            >
              {elapsedText}
            </span>
          )}
          {/* Status badge */}
          <span
            className="ml-auto font-sans text-[10px] px-[6px] py-[2px] rounded-full"
            style={{
              background:
                subagent.status === "done"
                  ? "#5FB58020"
                  : subagent.status === "error"
                    ? "#D9656520"
                    : "var(--color-accent-weak, rgba(232,131,58,0.13))",
              color:
                subagent.status === "done"
                  ? "#5FB580"
                  : subagent.status === "error"
                    ? "#D96565"
                    : "var(--color-fg-secondary)",
            }}
          >
            {subagent.status}
          </span>
        </div>

        {/* Scrollable body */}
        <div className="flex-1 overflow-y-auto px-[16px] py-[12px] flex flex-col gap-[16px]">
          {/* Prompt section */}
          <OverlaySection
            title="Prompt"
            content={subagent.promptPreview}
            collapsible
            monoFont={false}
          />

          {/* Output section */}
          {subagent.summary && (
            <OverlaySection
              title="Output"
              content={subagent.summary}
              collapsible={false}
              monoFont
            />
          )}
          {!subagent.summary && subagent.status === "running" && (
            <div
              className="text-[11px] font-sans"
              style={{ color: "var(--color-fg-tertiary)" }}
            >
              Still running…
            </div>
          )}
        </div>

        {/* Footer hint — no X button per UI-SPEC */}
        <div
          className="px-[16px] py-[8px] shrink-0 text-[10px] font-sans"
          style={{
            borderTop: "1px solid var(--color-border-subtle)",
            color: "var(--color-fg-tertiary)",
          }}
        >
          Press Esc or click outside to close
        </div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// OverlaySection — reusable prompt/output section
// ---------------------------------------------------------------------------

interface OverlaySectionProps {
  title: string;
  content: string;
  collapsible: boolean;
  monoFont: boolean;
}

function OverlaySection({
  title,
  content,
  collapsible,
  monoFont,
}: OverlaySectionProps) {
  return (
    <div className="flex flex-col gap-[6px]">
      {/* Section title */}
      <span
        className="font-sans font-semibold uppercase tracking-wide"
        style={{
          fontSize: "10px",
          color: "var(--color-fg-tertiary)",
          letterSpacing: "0.06em",
        }}
      >
        {title}
      </span>

      {/* Content */}
      <div
        className={[
          "rounded-[6px] px-[10px] py-[8px] text-[12px]",
          collapsible ? "line-clamp-3 hover:line-clamp-none transition-all" : "",
          monoFont ? "font-mono" : "font-sans",
          "whitespace-pre-wrap break-words overflow-y-auto",
          monoFont ? "max-h-[200px]" : "max-h-[120px]",
        ]
          .filter(Boolean)
          .join(" ")}
        style={{
          background: "var(--color-bg-deep, #0F0E0D)",
          color: "var(--color-fg-primary)",
          lineHeight: "1.5",
        }}
      >
        {content}
      </div>
    </div>
  );
}
