/**
 * CitationChip -- inline citation indicator below assistant replies.
 *
 * Renders when memory was used to generate a response. Shows a count of
 * referenced items and up to 2 preview source titles. Clicking the chip
 * expands the CitationExpansionPanel for full details.
 *
 * Layout: 28px height, inline-flex, RotateCcw icon + count + preview titles.
 * Motion: fade-in 200ms + translateY(4px -> 0) via CSS animation class.
 * Reduced motion: opacity-only, no translate.
 *
 * UI-SPEC references: Component 2 (Inline Citation Chip), Motion Contract.
 */

import { useEffect, useRef } from "react";
import { RotateCcw } from "lucide-react";
import type { CitationHit } from "../../types/memory";
import { useContextualTip } from "@/hooks/use-contextual-tip";
import { ContextualTip } from "@/components/onboarding/ContextualTip";

/** Maximum number of preview titles to show in the chip. */
const MAX_PREVIEW_TITLES = 2;

export interface CitationChipProps {
  /** Citation hits from memory recall for this message. */
  hits: CitationHit[];
  /** Called when the chip is clicked to expand the citation panel. */
  onExpand: () => void;
}

/**
 * Format the chip label text.
 * Pattern: "Referencing N item(s) . title1 . title2"
 */
function formatChipLabel(hits: CitationHit[]): {
  countText: string;
  previewTitles: string[];
} {
  const count = hits.length;
  const countText = `Referencing ${count} item${count === 1 ? "" : "s"}`;
  const previewTitles = hits
    .slice(0, MAX_PREVIEW_TITLES)
    .map((h) => h.source_title);
  return { countText, previewTitles };
}

/**
 * Inline citation chip that appears below assistant replies when memory was used.
 *
 * @param props.hits - Citation hits from memory recall.
 * @param props.onExpand - Callback when chip is clicked.
 */
export function CitationChip({ hits, onExpand }: CitationChipProps) {
  const { canShowTip, showTip, activeTips, onDismiss: dismissTip } = useContextualTip();
  const tipShownRef = useRef(false);

  // Show tip-memory-chip on first render with citations (one-time trigger)
  useEffect(() => {
    if (!tipShownRef.current && hits.length > 0 && canShowTip("tip-memory-chip")) {
      tipShownRef.current = true;
      showTip("tip-memory-chip");
    }
  }, [hits.length, canShowTip, showTip]);

  if (hits.length === 0) return null;

  const { countText, previewTitles } = formatChipLabel(hits);

  return (
    <div style={{ position: "relative", display: "inline-block" }}>
      {activeTips.has("tip-memory-chip") && (
        <div style={{ position: "absolute", bottom: "calc(100% + 8px)", left: 0, zIndex: 10 }}>
          <ContextualTip
            id="tip-memory-chip"
            body="Helios referenced your project memory. Click to see exactly what was used."
            onDismiss={() => dismissTip("tip-memory-chip")}
          />
        </div>
      )}
      <button
        type="button"
        onClick={onExpand}
        aria-describedby={
          activeTips.has("tip-memory-chip") ? "tooltip-tip-memory-chip" : undefined
        }
        className="
          inline-flex items-center h-[28px]
          bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)]
          rounded-lg px-2 gap-1
          hover:bg-[var(--color-accent-weak)] cursor-pointer
          transition-colors
          animate-citation-fade-in
          focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--color-accent)]
        "
        style={{
          transitionDuration: "var(--duration-medium)",
        }}
        aria-label={`${countText}. Click to see full citation details.`}
        data-testid="citation-chip"
      >
        <RotateCcw
          size={12}
          className="text-[var(--color-fg-secondary)] flex-shrink-0"
          aria-hidden="true"
        />
        <span className="text-[12px] font-[450] leading-[1.4] text-[var(--color-fg-secondary)] whitespace-nowrap">
          {countText}
        </span>
        {previewTitles.length > 0 && (
          <span className="text-[12px] font-[450] leading-[1.4] text-[var(--color-fg-secondary)] truncate max-w-[200px]">
            {previewTitles.map((title, i) => (
              <span key={i}>
                <span aria-hidden="true"> &middot; </span>
                <span className="truncate">{title}</span>
              </span>
            ))}
          </span>
        )}
      </button>
    </div>
  );
}
