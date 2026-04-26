/**
 * CitationExpansionPanel -- floating panel showing full citation details.
 *
 * Opens when the user clicks a CitationChip. Displays each memory hit with
 * its source title, snippet quote, HLC timestamp, and a "View source" link
 * that navigates to the artifact version at the cited HLC timestamp.
 *
 * Rendered as Radix Popover content, anchored below the CitationChip.
 * Keyboard: Escape closes panel, focus returns to chip (handled by Radix).
 * Motion: opacity 0->1, 200ms easeOutQuint via CSS animation class.
 *
 * UI-SPEC references: Component 3 (Citation Expansion Panel), Motion Contract.
 */

import { X } from "lucide-react";
import type { CitationHit } from "../../types/memory";

export interface CitationExpansionPanelProps {
  /** Citation hits from memory recall for this message. */
  hits: CitationHit[];
  /** Whether the panel is currently open (controls animation state). */
  open: boolean;
  /** Called to close the panel. */
  onClose: () => void;
}

/**
 * Format an HLC timestamp (Unix milliseconds) to a human-readable date string.
 *
 * @param hlcTimestamp - Unix milliseconds timestamp.
 * @returns Formatted date string, e.g. "Apr 12, 2026 at 14:30".
 */
function formatHlcTimestamp(hlcTimestamp: number): string {
  try {
    const date = new Date(hlcTimestamp);
    if (Number.isNaN(date.getTime())) return "Unknown date";
    return date.toLocaleDateString("en-US", {
      month: "short",
      day: "numeric",
      year: "numeric",
    }) + " at " + date.toLocaleTimeString("en-US", {
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    });
  } catch {
    return "Unknown date";
  }
}

/**
 * Handle "View source" navigation to artifact at HLC timestamp.
 * Validates hlc_timestamp per threat model T-09-04 before navigating.
 *
 * Currently a stub -- will wire to useArtifactStore.navigateToVersion
 * when that method is added in a future plan.
 *
 * @param hit - The citation hit to navigate to.
 */
function handleViewSource(hit: CitationHit): void {
  // T-09-04 mitigation: validate hlc_timestamp is a positive integer
  if (!Number.isInteger(hit.hlc_timestamp) || hit.hlc_timestamp <= 0) {
    return;
  }
  // TODO: wire to useArtifactStore.getState().navigateToVersion(hit.hlc_timestamp)
  // when navigateToVersion is implemented in the artifact store.
  console.debug("[citation] navigate to artifact at HLC", hit.hlc_timestamp);
}

/**
 * Floating panel showing full citation details for a message.
 *
 * @param props.hits - Citation hits from memory recall.
 * @param props.open - Whether the panel is open.
 * @param props.onClose - Callback to close the panel.
 */
export function CitationExpansionPanel({
  hits,
  open,
  onClose,
}: CitationExpansionPanelProps) {
  if (!open || hits.length === 0) return null;

  return (
    <div
      className="
        bg-[var(--color-bg-panel)] border border-[var(--color-border-subtle)]
        rounded-xl p-4 max-w-[480px] min-w-[280px]
        animate-citation-panel-open
      "
      role="dialog"
      aria-label="Memory used in this reply"
      data-testid="citation-expansion-panel"
    >
      {/* Header */}
      <div className="flex items-center justify-between mb-3">
        <h3 className="text-[13px] font-[450] leading-[1.45] text-[var(--color-fg-primary)]">
          Memory used in this reply
        </h3>
        <button
          type="button"
          onClick={onClose}
          className="
            flex items-center justify-center w-6 h-6 rounded
            text-[var(--color-fg-secondary)]
            hover:text-[var(--color-fg-primary)] hover:bg-[var(--color-bg-raised)]
            transition-colors
            focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--color-accent)]
          "
          style={{ transitionDuration: "var(--duration-fast)" }}
          aria-label="Close citation panel"
        >
          <X size={14} aria-hidden="true" />
        </button>
      </div>

      {/* Citation rows */}
      <div className="flex flex-col">
        {hits.map((hit, index) => (
          <div key={index}>
            {/* Separator between rows */}
            {index > 0 && (
              <div className="h-px bg-[var(--color-border-subtle)] my-3" />
            )}

            {/* Source title */}
            <p className="text-[13px] font-[450] leading-[1.45] text-[var(--color-fg-primary)] mb-1">
              {hit.source_title}
            </p>

            {/* Snippet quote (Granola pattern: tertiary foreground) */}
            <p className="text-[15px] font-[400] leading-[1.55] text-[var(--color-fg-tertiary)] mb-2">
              {hit.snippet}
            </p>

            {/* Metadata row: HLC timestamp (relevance_score is internal-only, hidden) */}
            <p className="text-[11px] font-[400] leading-[1.3] tracking-[0.005em] text-[var(--color-fg-secondary)] mb-1">
              {formatHlcTimestamp(hit.hlc_timestamp)}
            </p>

            {/* View source link */}
            <button
              type="button"
              onClick={() => handleViewSource(hit)}
              className="
                text-[12px] font-[450] leading-[1.4] tracking-[0.005em]
                text-[var(--color-accent)]
                hover:underline cursor-pointer
                bg-transparent border-none p-0
                focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--color-accent)]
              "
              aria-label={`View source for ${hit.source_title}`}
            >
              View source &rarr;
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
