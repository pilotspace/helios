/**
 * DiffHeader -- top bar for the diff view with version labels,
 * layout toggle, and Accept All / Reject All / Back controls.
 *
 * Layout toggle is a segmented control matching the Preview/Code
 * pattern from TopChrome.
 *
 * @module
 */
import { Check, X, ArrowLeft, Columns2, AlignJustify } from "lucide-react";
import type { LayoutMode } from "../../../hooks/use-diff-view";

interface DiffHeaderProps {
  /** Source version label (e.g., "v1"). */
  fromVersion: string;
  /** Target version label (e.g., "v2"). */
  toVersion: string;
  /** Current layout mode. */
  layoutMode: LayoutMode;
  /** Toggle between layout modes. */
  onToggleLayout: (mode: LayoutMode) => void;
  /** Accept all hunks. */
  onAcceptAll: () => void;
  /** Reject all hunks. */
  onRejectAll: () => void;
  /** Exit diff mode, return to current version view. */
  onBack: () => void;
}

/**
 * Diff view header with version labels, layout toggle, and bulk actions.
 */
export function DiffHeader({
  fromVersion,
  toVersion,
  layoutMode,
  onToggleLayout,
  onAcceptAll,
  onRejectAll,
  onBack,
}: DiffHeaderProps) {
  return (
    <div
      data-testid="diff-header"
      className="flex items-center justify-between px-[var(--spacing-md)] border-b border-[var(--color-border-subtle)]"
      style={{
        height: "44px",
        background: "var(--color-bg-panel)",
      }}
    >
      {/* Left: Back button + version labels */}
      <div className="flex items-center gap-[var(--spacing-sm)]">
        <button
          type="button"
          onClick={onBack}
          className="inline-flex items-center gap-1 text-[13px] cursor-pointer hover:underline"
          style={{ color: "var(--color-fg-secondary)" }}
          aria-label="Back to current version"
        >
          <ArrowLeft size={14} />
          Back
        </button>
        <span
          className="text-[13px] font-[500]"
          style={{ color: "var(--color-fg-primary)" }}
        >
          Comparing {fromVersion} → {toVersion}
        </span>
      </div>

      {/* Center: Layout toggle (segmented control) */}
      <div
        className="flex rounded-[var(--radius-sm)] overflow-hidden border border-[var(--color-border-subtle)]"
        role="radiogroup"
        aria-label="Diff layout mode"
      >
        <button
          type="button"
          role="radio"
          aria-checked={layoutMode === "side-by-side"}
          onClick={() => onToggleLayout("side-by-side")}
          className="inline-flex items-center gap-1 px-[var(--spacing-sm)] py-1 text-[12px] font-[500] cursor-pointer transition-colors"
          style={{
            background:
              layoutMode === "side-by-side"
                ? "var(--color-bg-raised)"
                : "transparent",
            color:
              layoutMode === "side-by-side"
                ? "var(--color-fg-primary)"
                : "var(--color-fg-tertiary)",
          }}
        >
          <Columns2 size={12} />
          Split
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={layoutMode === "inline"}
          onClick={() => onToggleLayout("inline")}
          className="inline-flex items-center gap-1 px-[var(--spacing-sm)] py-1 text-[12px] font-[500] cursor-pointer transition-colors"
          style={{
            background:
              layoutMode === "inline"
                ? "var(--color-bg-raised)"
                : "transparent",
            color:
              layoutMode === "inline"
                ? "var(--color-fg-primary)"
                : "var(--color-fg-tertiary)",
          }}
        >
          <AlignJustify size={12} />
          Unified
        </button>
      </div>

      {/* Right: Accept All / Reject All */}
      <div className="flex items-center gap-[var(--spacing-xs)]">
        <button
          type="button"
          onClick={onAcceptAll}
          className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-[var(--spacing-md)] text-[13px] font-[500] cursor-pointer hover:brightness-110 transition-colors"
          style={{
            minHeight: "32px",
            background: "var(--color-accent, oklch(75% 0.18 250))",
            color: "var(--color-bg-deep, #000)",
          }}
          aria-label="Accept all changes"
        >
          <Check size={14} />
          Accept all
        </button>
        <button
          type="button"
          onClick={onRejectAll}
          className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-[var(--spacing-md)] text-[13px] font-[500] cursor-pointer hover:bg-[var(--color-bg-raised)] transition-colors"
          style={{
            minHeight: "32px",
            background: "transparent",
            color: "var(--color-fg-secondary)",
            border: "1px solid var(--color-border-subtle)",
          }}
          aria-label="Reject all changes"
        >
          <X size={14} />
          Reject all
        </button>
      </div>
    </div>
  );
}
