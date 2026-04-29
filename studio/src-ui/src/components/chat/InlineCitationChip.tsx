/**
 * InlineCitationChip — per-token citation chip rendered inline in message text.
 *
 * Distinct from CitationChip (memory-recall summary pill) — this chip
 * represents a single parsed citation token ([scratchpad:N], [ep:HLC],
 * [artifact:path#range]) and opens the MemoryInspector panel on click.
 *
 * Visual: kbd-like, rounded-md, muted bg, monospace text, hover ring.
 * ARIA: real <button> element (preferred over role="button" div).
 *       aria-label="View {kind} {id}", Enter/Space activate via native button.
 *
 * @module
 */
import { useCallback, KeyboardEvent } from "react";
import type { CitationKind } from "@/lib/citation-parser";

export interface InlineCitationChipProps {
  /** Citation kind — determines icon and inspector view. */
  kind: CitationKind;
  /** Raw id string after the colon (line number, ULID, or path#range). */
  id: string;
  /** Display label (typically the raw token minus brackets). */
  label: string;
  /** Called when the chip is activated (click, Enter, Space). */
  onClick: () => void;
}

/** Map citation kind to a short monospace prefix shown in the chip. */
const KIND_PREFIX: Record<CitationKind, string> = {
  scratchpad: "sp",
  ep: "ep",
  artifact: "art",
};

/**
 * Inline citation chip that opens the MemoryInspector on activation.
 */
export function InlineCitationChip({
  kind,
  id,
  label,
  onClick,
}: InlineCitationChipProps) {
  const ariaLabel = `View ${kind} ${id}`;

  const handleKeyDown = useCallback(
    (e: KeyboardEvent<HTMLButtonElement>) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        onClick();
      }
    },
    [onClick],
  );

  return (
    <button
      type="button"
      aria-label={ariaLabel}
      data-testid="inline-citation-chip"
      data-kind={kind}
      data-id={id}
      onClick={onClick}
      onKeyDown={handleKeyDown}
      className={[
        "inline-flex items-center gap-[3px]",
        "px-[5px] py-[1px]",
        "rounded-[var(--radius-sm,4px)]",
        "font-mono text-[11px] leading-[1.5]",
        "select-none cursor-pointer",
        "border border-[var(--color-border-subtle)]",
        "bg-[var(--color-bg-raised)]",
        "text-[var(--color-fg-secondary)]",
        "transition-colors duration-150",
        "hover:bg-[var(--color-accent-weak)] hover:border-[var(--color-accent)]",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--color-accent)] focus-visible:ring-offset-1",
        "active:scale-[0.97]",
      ].join(" ")}
    >
      <span
        aria-hidden="true"
        className="opacity-60 text-[10px]"
        data-testid="inline-citation-chip-prefix"
      >
        {KIND_PREFIX[kind]}:
      </span>
      <span data-testid="inline-citation-chip-label">{label}</span>
    </button>
  );
}
