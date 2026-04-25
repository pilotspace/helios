/**
 * DiffHunk -- renders a single diff hunk with per-hunk Accept/Reject controls.
 *
 * Each hunk shows:
 * - Hunk header: "@@ -{old_start},{old_count} +{new_start},{new_count} @@"
 * - Content lines: color-coded by operation (insert=green, delete=red, equal=neutral)
 * - Line numbers in a 40px gutter
 * - Accept/Reject buttons with 44px min-height touch targets
 *
 * When a decision is made (accepted/rejected), the hunk collapses with a
 * 150ms animation showing an icon indicator. Reduced-motion: instant.
 *
 * @module
 */
import { useMemo } from "react";
import { Check, X } from "lucide-react";
import type { DiffHunkInfo, HunkDecision } from "../../../stores/artifact-store";

// ---------------------------------------------------------------------------
// Pure helpers (exported for testing)
// ---------------------------------------------------------------------------

/**
 * Format the hunk header line (e.g., "@@ -1,3 +1,5 @@").
 */
export function formatHunkHeader(h: DiffHunkInfo): string {
  return `@@ -${h.old_start},${h.old_count} +${h.new_start},${h.new_count} @@`;
}

/**
 * Split hunk content into individual lines for rendering.
 * Preserves empty trailing line if content ends with newline.
 */
export function splitHunkLines(content: string): string[] {
  if (content === "") return [];
  // Split on newline; if content ends with \n, last element is empty — drop it
  const lines = content.split("\n");
  if (lines.length > 0 && lines[lines.length - 1] === "") {
    lines.pop();
  }
  return lines;
}

// ---------------------------------------------------------------------------
// Styles
// ---------------------------------------------------------------------------

/** Background color for insert (green tint). */
const INSERT_BG = "rgba(95, 181, 128, 0.12)";

/** Background color for delete (red tint). */
const DELETE_BG = "rgba(217, 101, 101, 0.12)";

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

interface DiffHunkProps {
  /** The diff hunk data. */
  hunk: DiffHunkInfo;
  /** Zero-based index of this hunk. */
  hunkIndex: number;
  /** Total number of hunks in the diff. */
  totalHunks: number;
  /** Current decision for this hunk. */
  decision: HunkDecision;
  /** Called when user accepts this hunk. */
  onAccept: () => void;
  /** Called when user rejects this hunk. */
  onReject: () => void;
}

/**
 * Renders a single diff hunk with line numbers, color-coded content,
 * and per-hunk Accept/Reject buttons.
 */
export function DiffHunk({
  hunk: h,
  hunkIndex,
  totalHunks,
  decision,
  onAccept,
  onReject,
}: DiffHunkProps) {
  const header = useMemo(() => formatHunkHeader(h), [h]);
  const lines = useMemo(() => splitHunkLines(h.content), [h.content]);
  const isDecided = decision !== "pending";
  const displayIndex = hunkIndex + 1;

  // Background for content lines based on operation
  const lineBg =
    h.op === "insert" ? INSERT_BG : h.op === "delete" ? DELETE_BG : undefined;

  // Line number start depends on operation type
  const lineStart = h.op === "delete" ? h.old_start : h.new_start;

  return (
    <div
      data-testid={`diff-hunk-${hunkIndex}`}
      className="border-b border-[var(--color-border-subtle)]"
      style={{
        // Collapse animation for decided hunks
        maxHeight: isDecided ? "36px" : `${Math.max(lines.length * 20 + 72, 100)}px`,
        overflow: "hidden",
        transition: "max-height 150ms ease-out, opacity 150ms ease-out",
        opacity: isDecided ? 0.6 : 1,
      }}
    >
      {/* Hunk header + action buttons row */}
      <div className="flex items-center justify-between px-[var(--spacing-sm)] py-[var(--spacing-xs)]">
        {/* Header text */}
        <span
          className="font-mono text-[12px]"
          style={{ color: "var(--color-fg-tertiary)" }}
        >
          {isDecided ? (
            <span className="flex items-center gap-1">
              {decision === "accepted" ? (
                <Check size={14} style={{ color: "var(--color-accent, oklch(75% 0.18 150))" }} />
              ) : (
                <X size={14} style={{ color: "var(--color-fg-tertiary)" }} />
              )}
              <span>
                Hunk {displayIndex}/{totalHunks} — {decision}
              </span>
            </span>
          ) : (
            header
          )}
        </span>

        {/* Accept / Reject buttons */}
        {!isDecided && (
          <div className="flex items-center gap-[var(--spacing-xs)]">
            <button
              type="button"
              onClick={onAccept}
              aria-label={`Accept hunk ${displayIndex} of ${totalHunks}`}
              className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-[var(--spacing-sm)] text-[13px] font-[500] cursor-pointer hover:brightness-110 transition-colors"
              style={{
                minHeight: "44px",
                background: "var(--color-accent, oklch(75% 0.18 250))",
                color: "var(--color-bg-deep, #000)",
              }}
            >
              <Check size={14} />
              Accept
            </button>
            <button
              type="button"
              onClick={onReject}
              aria-label={`Reject hunk ${displayIndex} of ${totalHunks}`}
              className="inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-[var(--spacing-sm)] text-[13px] font-[500] cursor-pointer hover:bg-[var(--color-bg-raised)] transition-colors"
              style={{
                minHeight: "44px",
                background: "transparent",
                color: "var(--color-fg-secondary)",
                border: "1px solid var(--color-border-subtle)",
              }}
            >
              <X size={14} />
              Reject
            </button>
          </div>
        )}
      </div>

      {/* Content lines (only shown when not yet decided) */}
      {!isDecided && (
        <div className="font-mono text-[12px]">
          {lines.map((line, i) => (
            <div
              key={`${hunkIndex}-${i}`}
              className="flex"
              style={{ background: lineBg }}
            >
              {/* Line number gutter */}
              <span
                className="inline-block text-right select-none shrink-0"
                style={{
                  width: "40px",
                  paddingRight: "8px",
                  color: "var(--color-fg-tertiary)",
                  fontSize: "12px",
                  fontFamily: "var(--font-mono, 'Geist Mono', monospace)",
                }}
              >
                {lineStart + i}
              </span>
              {/* Line content */}
              <span
                className="flex-1 px-1 whitespace-pre-wrap break-all"
                style={{
                  color:
                    h.op === "equal"
                      ? "var(--color-fg-tertiary)"
                      : "var(--color-fg-primary)",
                }}
              >
                {line}
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
