/**
 * JumpToBottom -- floating pill button that smooth-scrolls the message list to the bottom.
 *
 * Visual specification (UI-SPEC Phase 4):
 * - ArrowDown icon (14px) + "Jump to bottom" label (13px / weight 400)
 * - Accent fill: `--color-accent` bg, white text, no border
 * - Shadow: `0 4px 12px rgba(0,0,0,0.4)` (warm dark)
 * - Pill: min-width 120px, height 36px, border-radius 18px (full pill)
 * - Enter: opacity + translateY(-8px -> 0) over 200ms easeOutQuint
 * - Exit: opacity + translateY(0 -> 8px) over 150ms easeOutQuint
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
        role="button"
        onClick={onClick}
        aria-label="Jump to bottom of conversation"
        className="pointer-events-auto flex items-center justify-center gap-[6px] bg-[var(--color-accent)] text-white shadow-[0_4px_12px_rgba(0,0,0,0.4)] hover:brightness-[0.92] cursor-pointer select-none min-w-[120px] h-[36px] rounded-[18px]"
        style={{
          opacity: visible ? 1 : 0,
          transform: visible ? "translateY(0)" : "translateY(8px)",
          transition: visible
            ? "opacity 200ms cubic-bezier(0.22, 1, 0.36, 1), transform 200ms cubic-bezier(0.22, 1, 0.36, 1)"
            : "opacity 150ms cubic-bezier(0.22, 1, 0.36, 1), transform 150ms cubic-bezier(0.22, 1, 0.36, 1)",
          pointerEvents: visible ? "auto" : "none",
        }}
        tabIndex={visible ? 0 : -1}
      >
        <ArrowDown size={14} strokeWidth={2} />
        <span style={{ fontSize: "13px", fontWeight: 400, lineHeight: 1.4 }}>
          Jump to bottom
        </span>
      </button>
    </div>
  );
}
