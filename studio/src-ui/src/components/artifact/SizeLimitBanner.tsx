/**
 * SizeLimitBanner -- displayed when an artifact exceeds its ART-19 size limit.
 *
 * Amber left border, warning background, slide-down animation.
 * Shows AlertTriangle icon + "Content too large to render ({actual} / {limit})".
 *
 * @module
 */
import { AlertTriangle } from "lucide-react";

interface SizeLimitBannerProps {
  /** Human-readable actual content size (e.g. "523.4 KB"). */
  actualSize: string;
  /** Human-readable size limit (e.g. "500.0 KB"). */
  limitSize: string;
}

/**
 * Warning banner for content exceeding ART-19 size limits.
 */
export function SizeLimitBanner({ actualSize, limitSize }: SizeLimitBannerProps) {
  return (
    <div
      data-testid="size-limit-banner"
      className="absolute top-0 left-0 right-0 flex items-center gap-[var(--spacing-sm)] px-[var(--spacing-md)] py-[var(--spacing-sm)]"
      style={{
        background: "color-mix(in oklch, var(--color-warning) 15%, transparent)",
        borderLeft: "2px solid var(--color-warning)",
        animation: "slide-down var(--duration-medium) var(--ease-workhorse) forwards",
      }}
    >
      <AlertTriangle
        size={16}
        className="text-[var(--color-warning)] shrink-0"
      />
      <span className="text-ui-default text-[var(--color-fg-primary)]">
        Content too large to render ({actualSize} / {limitSize})
      </span>
    </div>
  );
}
