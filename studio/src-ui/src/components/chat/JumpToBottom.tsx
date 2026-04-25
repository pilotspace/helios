/**
 * JumpToBottom — floating pill button that smooth-scrolls the message list to the bottom.
 *
 * Visual specification (UI-SPEC §Chat):
 * - ArrowDown icon (14px) + "Jump to bottom" label (12px / weight 450)
 * - `--color-bg-raised` fill, `--color-border-subtle` border, `rounded-full`
 * - `px-[12px] py-[6px]`
 * - Positioned fixed, horizontally centered, 16px above the composer's top edge
 * - Appear: 200ms opacity fade via `--ease-workhorse`
 * - Disappear: 150ms opacity fade via `--ease-resize`
 * - `aria-live="polite"` + `aria-label` for screen readers
 */

import { ArrowDown } from "lucide-react";

interface JumpToBottomProps {
  /** Whether the pill is visible. */
  visible: boolean;
  /** Called when user clicks the pill. Parent handles the actual scroll. */
  onClick: () => void;
}

export function JumpToBottom({ visible, onClick }: JumpToBottomProps) {
  return (
    <div
      aria-live="polite"
      className="pointer-events-none absolute bottom-[16px] left-0 right-0 flex justify-center z-10"
    >
      <button
        type="button"
        onClick={onClick}
        aria-label="Jump to bottom of conversation"
        className="pointer-events-auto flex items-center gap-[6px] bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-full px-[12px] py-[6px] text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)] hover:border-[var(--color-border-strong)] cursor-pointer select-none"
        style={{
          opacity: visible ? 1 : 0,
          transition: visible
            ? "opacity 200ms var(--ease-workhorse)"
            : "opacity 150ms var(--ease-resize)",
          pointerEvents: visible ? "auto" : "none",
        }}
        tabIndex={visible ? 0 : -1}
      >
        <ArrowDown size={14} strokeWidth={2} />
        <span
          style={{ fontSize: "12px", fontWeight: 450, lineHeight: 1.4 }}
        >
          Jump to bottom
        </span>
      </button>
    </div>
  );
}
