/**
 * BiTemporalTooltip -- hover tooltip showing bi-temporal timestamps
 * for a memory entry.
 *
 * Displays three timestamp rows:
 * 1. "When it happened" -- valid_time (when the remembered event occurred)
 * 2. "When recorded" -- transaction_time (when Lunaris ingested it)
 * 3. "Superseded" -- superseded_at (null = Active in green, else date in warning)
 *
 * Per UI-SPEC Component 6 (MEM-S08):
 * - Container: --bg-raised, 1px --border-subtle, 8px radius, 12px padding
 * - Min-width: 224px, max-width: 320px
 * - Motion: 150ms opacity fade
 * - Date format: "Apr 12, 2026 at 14:30" via Intl.DateTimeFormat
 *
 * Relies on TooltipProvider at app shell level (Shell.tsx).
 */
import type { ReactNode } from "react";
import {
  Tooltip,
  TooltipTrigger,
  TooltipContent,
} from "@/components/ui/tooltip";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface BiTemporalTooltipProps {
  /** Unix ms -- when the remembered event actually happened. */
  validTime: number;
  /** Unix ms -- when Lunaris recorded this entry. */
  transactionTime: number;
  /** Unix ms -- when this entry was superseded, or null if still active. */
  supersededAt: number | null;
  /** Trigger element (e.g. metadata text). */
  children: ReactNode;
}

// ---------------------------------------------------------------------------
// Date formatter (shared singleton)
// ---------------------------------------------------------------------------

const dateFormatter = new Intl.DateTimeFormat("en-US", {
  month: "short",
  day: "numeric",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
  hour12: false,
});

function formatTimestamp(ms: number): string {
  const parts = dateFormatter.formatToParts(new Date(ms));
  const month = parts.find((p) => p.type === "month")?.value ?? "";
  const day = parts.find((p) => p.type === "day")?.value ?? "";
  const year = parts.find((p) => p.type === "year")?.value ?? "";
  const hour = parts.find((p) => p.type === "hour")?.value ?? "00";
  const minute = parts.find((p) => p.type === "minute")?.value ?? "00";
  return `${month} ${day}, ${year} at ${hour}:${minute}`;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function BiTemporalTooltip({
  validTime,
  transactionTime,
  supersededAt,
  children,
}: BiTemporalTooltipProps) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent
        sideOffset={4}
        className="z-50 bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-lg p-3 min-w-[224px] max-w-[320px] shadow-lg"
        style={{
          animation: "none",
          opacity: 1,
          transition: "opacity 150ms ease",
        }}
      >
        {/* Row 1: When it happened */}
        <div className="flex flex-col gap-[2px]">
          <span
            style={{
              fontSize: "12px",
              fontWeight: 450,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color: "var(--color-fg-secondary)",
            }}
          >
            When it happened
          </span>
          <span
            style={{
              fontSize: "12px",
              fontWeight: 400,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color: "var(--color-fg-primary)",
            }}
          >
            {formatTimestamp(validTime)}
          </span>
        </div>

        {/* Divider */}
        <div
          className="my-2"
          style={{
            height: "1px",
            backgroundColor: "var(--color-border-subtle)",
          }}
        />

        {/* Row 2: When recorded */}
        <div className="flex flex-col gap-[2px]">
          <span
            style={{
              fontSize: "12px",
              fontWeight: 450,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color: "var(--color-fg-secondary)",
            }}
          >
            When recorded
          </span>
          <span
            style={{
              fontSize: "12px",
              fontWeight: 400,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color: "var(--color-fg-primary)",
            }}
          >
            {formatTimestamp(transactionTime)}
          </span>
        </div>

        {/* Divider */}
        <div
          className="my-2"
          style={{
            height: "1px",
            backgroundColor: "var(--color-border-subtle)",
          }}
        />

        {/* Row 3: Superseded */}
        <div className="flex flex-col gap-[2px]">
          <span
            style={{
              fontSize: "12px",
              fontWeight: 450,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color: "var(--color-fg-secondary)",
            }}
          >
            Superseded
          </span>
          <span
            style={{
              fontSize: "12px",
              fontWeight: 400,
              lineHeight: 1.4,
              letterSpacing: "0.005em",
              color:
                supersededAt !== null
                  ? "var(--color-warning)"
                  : "var(--color-success)",
            }}
          >
            {supersededAt !== null ? formatTimestamp(supersededAt) : "Active"}
          </span>
        </div>
      </TooltipContent>
    </Tooltip>
  );
}
