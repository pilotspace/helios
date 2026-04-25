/**
 * SideBySideDiff -- two-column layout for large diffs (>10 changed lines).
 *
 * Left column: "Before (vN)" with old content, delete lines highlighted.
 * Right column: "After (vN)" with new content, insert lines highlighted.
 * Hunks are aligned across columns with accept/reject controls between them.
 *
 * @module
 */
import { useMemo } from "react";
import { DiffHunk } from "./DiffHunk";
import { splitHunkLines } from "./DiffHunk";
import type { DiffHunkInfo, HunkDecision } from "../../../stores/artifact-store";

// ---------------------------------------------------------------------------
// Pure helpers (exported for testing)
// ---------------------------------------------------------------------------

/**
 * Partition hunks into old-side (delete + equal) and new-side (insert + equal).
 * Returns pairs for aligned rendering.
 */
export function partitionHunks(hunks: DiffHunkInfo[]): {
  oldHunks: Array<{ hunk: DiffHunkInfo; originalIndex: number } | null>;
  newHunks: Array<{ hunk: DiffHunkInfo; originalIndex: number } | null>;
} {
  const oldHunks: Array<{ hunk: DiffHunkInfo; originalIndex: number } | null> = [];
  const newHunks: Array<{ hunk: DiffHunkInfo; originalIndex: number } | null> = [];

  for (let i = 0; i < hunks.length; i++) {
    const h = hunks[i]!;
    if (h.op === "equal") {
      oldHunks.push({ hunk: h, originalIndex: i });
      newHunks.push({ hunk: h, originalIndex: i });
    } else if (h.op === "delete") {
      oldHunks.push({ hunk: h, originalIndex: i });
      newHunks.push(null); // placeholder for alignment
    } else if (h.op === "insert") {
      oldHunks.push(null); // placeholder for alignment
      newHunks.push({ hunk: h, originalIndex: i });
    }
  }

  return { oldHunks, newHunks };
}

// ---------------------------------------------------------------------------
// Styles
// ---------------------------------------------------------------------------

/** Background color for insert (green tint). */
const INSERT_BG = "rgba(95, 181, 128, 0.12)";

/** Background color for delete (red tint). */
const DELETE_BG = "rgba(217, 101, 101, 0.12)";

// ---------------------------------------------------------------------------
// Sub-components
// ---------------------------------------------------------------------------

interface SideColumnProps {
  label: string;
  entries: Array<{ hunk: DiffHunkInfo; originalIndex: number } | null>;
}

/** Render one side (old or new) of the side-by-side diff. */
function SideColumn({ label, entries }: SideColumnProps) {
  return (
    <div className="flex-1 min-w-0 overflow-auto">
      {/* Column header */}
      <div
        className="sticky top-0 z-10 px-[var(--spacing-sm)] py-[var(--spacing-xs)] border-b border-[var(--color-border-subtle)]"
        style={{
          background: "var(--color-bg-panel)",
          fontSize: "14px",
          fontWeight: 600,
          fontFamily: "var(--font-sans, 'Geist', sans-serif)",
          color: "var(--color-fg-secondary)",
          lineHeight: "28px",
        }}
      >
        {label}
      </div>

      {/* Content lines */}
      <div className="font-mono text-[12px]">
        {entries.map((entry, i) => {
          if (entry === null) {
            // Alignment placeholder
            return (
              <div
                key={`placeholder-${i}`}
                className="px-[var(--spacing-sm)] py-1"
                style={{
                  minHeight: "20px",
                  background: "var(--color-bg-deep)",
                  opacity: 0.3,
                }}
              />
            );
          }

          const { hunk: h } = entry;
          const lines = splitHunkLines(h.content);
          const bg =
            h.op === "delete"
              ? DELETE_BG
              : h.op === "insert"
                ? INSERT_BG
                : undefined;
          const lineStart = h.op === "insert" ? h.new_start : h.old_start;

          return (
            <div key={`side-${i}`}>
              {lines.map((line, li) => (
                <div
                  key={`${i}-${li}`}
                  className="flex"
                  style={{ background: bg, minHeight: "20px" }}
                >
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
                    {lineStart + li}
                  </span>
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
          );
        })}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main component
// ---------------------------------------------------------------------------

interface SideBySideDiffProps {
  /** Ordered diff hunks from the backend. */
  hunks: DiffHunkInfo[];
  /** Per-hunk decisions keyed by hunk index. */
  decisions: Record<number, HunkDecision>;
  /** Called when user accepts a hunk. */
  onAcceptHunk: (hunkIndex: number) => void;
  /** Called when user rejects a hunk. */
  onRejectHunk: (hunkIndex: number) => void;
  /** Full content of the old version (for display context). */
  oldContent: string;
  /** Full content of the new version (for display context). */
  newContent: string;
}

/**
 * Two-column side-by-side diff view for large changes.
 *
 * Renders old content on the left and new content on the right with
 * aligned hunks and per-hunk accept/reject controls in the center gutter.
 */
export function SideBySideDiff({
  hunks,
  decisions,
  onAcceptHunk,
  onRejectHunk,
}: SideBySideDiffProps) {
  const { oldHunks, newHunks } = useMemo(() => partitionHunks(hunks), [hunks]);

  // Non-equal hunks need accept/reject controls
  const actionableHunks = useMemo(
    () =>
      hunks
        .map((h, i) => ({ hunk: h, index: i }))
        .filter((e) => e.hunk.op !== "equal"),
    [hunks],
  );

  return (
    <div data-testid="side-by-side-diff" className="flex flex-col h-full">
      {/* Two-column layout */}
      <div className="flex flex-1 min-h-0">
        <SideColumn label="Before" entries={oldHunks} />
        <div
          className="shrink-0 border-x border-[var(--color-border-subtle)]"
          style={{ width: "1px" }}
        />
        <SideColumn label="After" entries={newHunks} />
      </div>

      {/* Per-hunk action controls (below the columns) */}
      <div className="border-t border-[var(--color-border-subtle)]">
        {actionableHunks.map(({ hunk: h, index: i }) => (
          <DiffHunk
            key={`action-hunk-${i}`}
            hunk={h}
            hunkIndex={i}
            totalHunks={hunks.length}
            decision={decisions[i] ?? "pending"}
            onAccept={() => onAcceptHunk(i)}
            onReject={() => onRejectHunk(i)}
          />
        ))}
      </div>
    </div>
  );
}
