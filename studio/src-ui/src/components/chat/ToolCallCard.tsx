/**
 * ToolCallCard — individual tool call display with status pill and result.
 *
 * Shows a single tool invocation with:
 * - Top row: tool icon (14px) + tool name (14px/450) + status pill
 * - Middle: tool arguments as pre-formatted text (Geist Mono 11px, --bg-deep)
 * - Bottom: tool result in same styling
 * - Error state: card auto-expands (entry.expanded = true from store), border
 *   changes to #D96565, result section shows error in red
 *
 * T-10-16: Tool inputPreview rendered as pre-formatted text (font-mono,
 * no innerHTML). HTML entities are rendered as text by React's JSX.
 *
 * AGT-16: entry.expanded is pre-set by agent-store for errors.
 *
 * UI-SPEC Section 8.
 */

import { useState } from "react";
import { Wrench } from "lucide-react";
import type { ToolCallEntry } from "../../types/agent";

// ---------------------------------------------------------------------------
// Status pill helper
// ---------------------------------------------------------------------------

interface StatusPillProps {
  status: ToolCallEntry["status"];
}

function StatusPill({ status }: StatusPillProps) {
  const config = {
    running: {
      label: "Running",
      bg: "#E0B05020",
      color: "#E0B050",
    },
    done: {
      label: "Done",
      bg: "#5FB58020",
      color: "#5FB580",
    },
    error: {
      label: "Failed",
      bg: "#D9656520",
      color: "#D96565",
    },
  }[status];

  return (
    <span
      className="font-mono shrink-0 px-[6px] rounded-full"
      style={{
        fontSize: "10px",
        height: "18px",
        lineHeight: "18px",
        display: "inline-flex",
        alignItems: "center",
        background: config.bg,
        color: config.color,
      }}
    >
      {config.label}
    </span>
  );
}

// ---------------------------------------------------------------------------
// ToolCallCard
// ---------------------------------------------------------------------------

export interface ToolCallCardProps {
  entry: ToolCallEntry;
  /** Force expand all cards (from PhaseGroup "Expand all" button). */
  forceExpanded?: boolean;
}

export function ToolCallCard({ entry, forceExpanded = false }: ToolCallCardProps) {
  // AGT-16: entry.expanded is set to true by agent-store for errors
  const [localExpanded, setLocalExpanded] = useState(entry.expanded);

  const isExpanded = localExpanded || forceExpanded || entry.expanded;
  const isError = entry.status === "error";

  const borderColor = isError
    ? "#D96565"
    : "var(--color-border-subtle)";

  return (
    <div
      className="flex flex-col font-sans"
      style={{
        padding: "8px",
        borderRadius: "10px",
        border: `1px solid ${borderColor}`,
        background: "var(--color-bg-raised)",
        gap: "0",
      }}
    >
      {/* Top row: tool icon + name + status pill + expand toggle */}
      <div
        className="flex items-center gap-[6px] cursor-pointer select-none"
        onClick={() => setLocalExpanded((v) => !v)}
        role="button"
        tabIndex={0}
        aria-expanded={isExpanded}
        aria-label={`${entry.toolName}: ${entry.status}. Click to ${isExpanded ? "collapse" : "expand"}.`}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            setLocalExpanded((v) => !v);
          }
        }}
      >
        {/* Tool icon (14px) */}
        <Wrench
          size={14}
          className="shrink-0"
          style={{ color: "var(--color-fg-tertiary)" }}
        />

        {/* Tool name — 14px/450 --fg-primary */}
        <span
          className="flex-1 truncate"
          style={{
            fontSize: "14px",
            fontWeight: 450,
            color: "var(--color-fg-primary)",
          }}
        >
          {entry.toolName}
        </span>

        {/* Status pill */}
        <StatusPill status={entry.status} />
      </div>

      {/* Expanded body — tool arguments + result */}
      {isExpanded && (
        <div className="flex flex-col gap-[6px] mt-[8px]">
          {/* Tool arguments — pre-formatted text (T-10-16: no innerHTML) */}
          {entry.inputPreview && (
            <div
              className="font-mono rounded-[8px] px-[8px] py-[8px] whitespace-pre-wrap break-all overflow-x-auto"
              style={{
                fontSize: "11px",
                background: "var(--color-bg-deep, #0A0908)",
                color: "var(--color-fg-secondary)",
                lineHeight: "1.5",
                maxHeight: "200px",
                overflowY: "auto",
              }}
            >
              {/* React renders this as text — HTML entities are NOT interpreted */}
              {entry.inputPreview}
            </div>
          )}

          {/* Tool result / summary */}
          {entry.summary && (
            <div
              className="font-mono rounded-[8px] px-[8px] py-[8px] whitespace-pre-wrap break-all overflow-x-auto"
              style={{
                fontSize: "11px",
                background: "var(--color-bg-deep, #0A0908)",
                color: isError ? "#D96565" : "var(--color-fg-secondary)",
                lineHeight: "1.5",
                maxHeight: "300px",
                overflowY: "auto",
              }}
            >
              {/* React renders this as text — HTML entities are NOT interpreted */}
              {entry.summary}
            </div>
          )}
          {!entry.summary && entry.status === "running" && (
            <span
              className="font-sans text-[11px]"
              style={{ color: "var(--color-fg-tertiary)" }}
            >
              Running…
            </span>
          )}
        </div>
      )}
    </div>
  );
}
