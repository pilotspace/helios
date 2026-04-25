/**
 * Loading fallback component for renderer Suspense boundaries.
 *
 * Displays a centered spinner (Lucide Loader2 with animate-spin) and
 * "Loading renderer..." text in `--fg-secondary`. Used both for the
 * initial React.lazy load and when `tab.content === null` (fetching
 * artifact content from backend).
 */
import { Loader2 } from "lucide-react";

export function LoadingFallback() {
  return (
    <div className="flex flex-col items-center justify-center h-full gap-3">
      <Loader2 className="w-6 h-6 animate-spin text-[var(--fg-secondary)]" />
      <span className="text-sm text-[var(--fg-secondary)]">
        Loading renderer...
      </span>
    </div>
  );
}

/**
 * Size limit exceeded banner for artifact content (ART-19).
 *
 * Displays a warning banner when content size exceeds the per-kind limit.
 * Visual contract: amber left border 2px, warning background at 15% alpha,
 * AlertTriangle icon, size info text.
 */
import { AlertTriangle } from "lucide-react";

/** Format byte count to human-readable string. */
function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function SizeLimitBanner({
  actualSize,
  limitSize,
}: {
  actualSize: number;
  limitSize: number;
}) {
  return (
    <div className="flex flex-col items-center justify-center h-full">
      <div className="flex items-center gap-3 border-l-2 border-[var(--warning,#E0B050)] bg-[color-mix(in_oklch,var(--warning,#E0B050)_15%,transparent)] rounded-r-lg px-4 py-3 max-w-md">
        <AlertTriangle className="w-4 h-4 shrink-0 text-[var(--warning,#E0B050)]" />
        <span className="text-[13px] text-[var(--fg-primary)]">
          Content too large to render ({formatBytes(actualSize)} /{" "}
          {formatBytes(limitSize)})
        </span>
      </div>
    </div>
  );
}
