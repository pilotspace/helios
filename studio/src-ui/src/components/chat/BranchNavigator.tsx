/**
 * BranchNavigator -- inline chevron-left N/M chevron-right control for
 * navigating sibling branches on messages with multiple variants.
 *
 * Renders only when total > 1 (the parent component gates this).
 * Arrows disable at the first/last sibling positions.
 *
 * Visual spec (UI-SPEC Chat / 04-CONTEXT):
 * - Height: 24px; icons 16px (ChevronLeft, ChevronRight from lucide-react)
 * - Counter: 13px / 400 / --fg-secondary, format "N/M"
 * - Disabled arrows: --fg-tertiary, cursor not-allowed
 * - Enabled arrows: --fg-secondary, hover -> --fg-primary, 80ms transition
 * - aria-label "Branch N of M" with aria-live="polite" on container
 *
 * Threat mitigation T-04-16: switchBranch validates targetSiblingId at
 * the store level (Plan 02 guard). This component trusts siblingIds from
 * the store and does not independently validate.
 */

import { ChevronLeft, ChevronRight } from "lucide-react";

interface BranchNavigatorProps {
  /** 1-based index of the current sibling. */
  current: number;
  /** Total number of siblings at this branch point. */
  total: number;
  /** Ordered array of sibling message IDs. */
  siblingIds: string[];
  /** ID of the message currently displayed at this branch point. */
  messageId: string;
  /** Callback to switch branches. Typically wired to useMessageStore.switchBranch. */
  onSwitch: (messageId: string, targetSiblingId: string) => void;
}

export function BranchNavigator({
  current,
  total,
  siblingIds,
  messageId,
  onSwitch,
}: BranchNavigatorProps) {
  const isFirst = current === 1;
  const isLast = current === total;

  const handlePrev = () => {
    const prevId = siblingIds[current - 2];
    if (prevId !== undefined) {
      onSwitch(messageId, prevId);
    }
  };

  const handleNext = () => {
    const nextId = siblingIds[current];
    if (nextId !== undefined) {
      onSwitch(messageId, nextId);
    }
  };

  return (
    <div
      className="inline-flex items-center gap-[var(--spacing-xs)]"
      style={{ height: "24px" }}
      aria-label={`Branch ${current} of ${total}`}
      aria-live="polite"
      role="navigation"
      data-testid="branch-navigator"
    >
      {/* Previous sibling arrow */}
      <button
        type="button"
        onClick={handlePrev}
        disabled={isFirst}
        aria-label="Previous branch"
        className={`flex items-center justify-center w-[24px] h-[24px] rounded-[var(--radius-sm)] ${
          isFirst
            ? "text-[var(--color-fg-tertiary)] cursor-not-allowed"
            : "text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] cursor-pointer"
        }`}
        style={{
          transition: "color 80ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
        tabIndex={isFirst ? -1 : 0}
      >
        <ChevronLeft size={16} strokeWidth={2} />
      </button>

      {/* N/M counter */}
      <span
        className="text-[var(--color-fg-secondary)] select-none"
        style={{ fontSize: "13px", fontWeight: 400, lineHeight: 1 }}
      >
        {current}/{total}
      </span>

      {/* Next sibling arrow */}
      <button
        type="button"
        onClick={handleNext}
        disabled={isLast}
        aria-label="Next branch"
        className={`flex items-center justify-center w-[24px] h-[24px] rounded-[var(--radius-sm)] ${
          isLast
            ? "text-[var(--color-fg-tertiary)] cursor-not-allowed"
            : "text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] cursor-pointer"
        }`}
        style={{
          transition: "color 80ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
        tabIndex={isLast ? -1 : 0}
      >
        <ChevronRight size={16} strokeWidth={2} />
      </button>
    </div>
  );
}
