/**
 * InlineDiff -- single-column unified diff view for small changes (<=10 lines).
 *
 * Maps hunks to DiffHunk components in a linear flow with per-hunk
 * Accept/Reject controls inline.
 *
 * @module
 */
import { DiffHunk } from "./DiffHunk";
import type { DiffHunkInfo, HunkDecision } from "../../../stores/artifact-store";

interface InlineDiffProps {
  /** Ordered diff hunks from the backend. */
  hunks: DiffHunkInfo[];
  /** Per-hunk decisions keyed by hunk index. */
  decisions: Record<number, HunkDecision>;
  /** Called when user accepts a hunk. */
  onAcceptHunk: (hunkIndex: number) => void;
  /** Called when user rejects a hunk. */
  onRejectHunk: (hunkIndex: number) => void;
}

/**
 * Single-column unified diff view for small changes.
 * Shows all hunks sequentially with inline accept/reject controls.
 */
export function InlineDiff({
  hunks,
  decisions,
  onAcceptHunk,
  onRejectHunk,
}: InlineDiffProps) {
  return (
    <div data-testid="inline-diff" className="flex flex-col">
      {hunks.map((h, i) => (
        <DiffHunk
          key={`inline-hunk-${i}`}
          hunk={h}
          hunkIndex={i}
          totalHunks={hunks.length}
          decision={decisions[i] ?? "pending"}
          onAccept={() => onAcceptHunk(i)}
          onReject={() => onRejectHunk(i)}
        />
      ))}
    </div>
  );
}
