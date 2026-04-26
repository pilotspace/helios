/**
 * SubagentPill — inline pill rendered at Task tool invocation points.
 *
 * Displays a compact pill per spawned subagent with:
 * - 2px left-border in the agent's assigned hue color (not fill)
 * - Running state: pulsing border + Loader2 spinner
 * - Done state: Check icon in success color
 * - Error state: XCircle icon in error color
 * - Click opens SubagentOverlay with full prompt + output
 *
 * UI-SPEC Section 3 (AGT-04, AGT-05).
 * T-10-17: Prompt text is user's own content — no cross-user boundary.
 */

import { useState } from "react";
import { Loader2, Check, XCircle } from "lucide-react";
import type { Subagent } from "../../types/agent";
import { SubagentOverlay } from "./SubagentOverlay";

// ---------------------------------------------------------------------------
// Hue palette — 6 dark/light pairs from UI-SPEC §Color (subagent pill palette)
// ---------------------------------------------------------------------------

const SUBAGENT_HUES: { dark: string; light: string }[] = [
  { dark: "#6B8CFF", light: "#3B5CE0" },
  { dark: "#9B6BFF", light: "#6B3BE0" },
  { dark: "#FF6B9B", light: "#CC3070" },
  { dark: "#6BFFB8", light: "#208060" },
  { dark: "#FFD06B", light: "#B07820" },
  { dark: "#6BD4FF", light: "#2080B0" },
];

function getHue(hueIndex: number): string {
  const entry = SUBAGENT_HUES[hueIndex % SUBAGENT_HUES.length];
  // Default to dark theme hue (light theme support is future work)
  return entry ? entry.dark : "#6B8CFF";
}

// ---------------------------------------------------------------------------
// Elapsed formatting helper
// ---------------------------------------------------------------------------

function formatElapsed(ms: number | undefined): string {
  if (ms == null) return "";
  const s = ms / 1000;
  return `${s.toFixed(1)}s`;
}

// ---------------------------------------------------------------------------
// SubagentPill
// ---------------------------------------------------------------------------

export interface SubagentPillProps {
  subagent: Subagent;
}

export function SubagentPill({ subagent }: SubagentPillProps) {
  const [overlayOpen, setOverlayOpen] = useState(false);
  const hue = getHue(subagent.hueIndex);

  const isRunning = subagent.status === "running";
  const isDone = subagent.status === "done";
  const isError = subagent.status === "error";

  const statusLabel = isRunning
    ? "running"
    : isDone
      ? "done"
      : "error";

  const ariaLabel = `@${subagent.name}: ${statusLabel}. Click to expand.`;

  // Summary text — per UI-SPEC §3: "{present-tense action}..." for running,
  // "{past-tense result} · {elapsed}" for done
  const summaryText =
    isRunning
      ? `${subagent.promptPreview}…`
      : subagent.summary
        ? `${subagent.summary}${subagent.elapsedMs != null ? ` · ${formatElapsed(subagent.elapsedMs)}` : ""}`
        : subagent.promptPreview;

  return (
    <>
      {/* Pill */}
      <div
        role="button"
        tabIndex={0}
        aria-label={ariaLabel}
        onClick={() => setOverlayOpen(true)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            setOverlayOpen(true);
          }
        }}
        style={{
          borderLeft: `2px solid ${hue}`,
          animation: isRunning
            ? `subagent-pulse-${subagent.hueIndex % SUBAGENT_HUES.length} 1.6s ease-in-out infinite`
            : undefined,
        }}
        className={[
          // Base pill sizing — 24px height per UI-SPEC §Spacing
          "inline-flex items-center gap-[6px] cursor-pointer",
          "h-[24px] px-[8px] rounded-[4px]",
          "bg-[var(--color-bg-raised)] opacity-90",
          "font-sans text-[11px] font-normal text-[var(--color-fg-secondary)]",
          "select-none outline-none",
          "focus-visible:ring-2 focus-visible:ring-[var(--color-accent)]",
          "hover:opacity-100 transition-opacity",
          isRunning ? "animate-subagent-running" : "",
        ]
          .filter(Boolean)
          .join(" ")}
      >
        {/* Status icon (12px) */}
        {isRunning && (
          <Loader2
            size={12}
            className="animate-spin shrink-0 text-[var(--color-fg-tertiary)]"
          />
        )}
        {isDone && (
          <Check
            size={12}
            className="shrink-0"
            style={{ color: "#5FB580" }}
          />
        )}
        {isError && (
          <XCircle
            size={12}
            className="shrink-0"
            style={{ color: "#D96565" }}
          />
        )}

        {/* Label: @name · summary */}
        <span className="truncate max-w-[320px]">
          <span className="text-[var(--color-fg-primary)]">
            @{subagent.name}
          </span>
          {" · "}
          {summaryText}
        </span>
      </div>

      {/* Overlay */}
      <SubagentOverlay
        subagent={subagent}
        open={overlayOpen}
        onClose={() => setOverlayOpen(false)}
      />
    </>
  );
}
