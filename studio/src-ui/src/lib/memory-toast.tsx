/**
 * Memory write toast utility.
 *
 * Fires a sonner toast with accent left-border, summary text (truncated
 * to 48 chars), Undo action (calls delete IPC), and Manage action
 * (navigates to Settings > Memory).
 *
 * UI-SPEC copywriting contract:
 *   "Saved: [summary max 48 chars] . Undo . Manage"
 *   Auto-dismiss: 6 seconds
 *   Max 3 visible stacked (sonner default)
 *
 * @see 09-UI-SPEC.md Component 4: Memory Write Toast
 */
import { toast } from "sonner";
import { BookmarkPlus } from "lucide-react";

/**
 * Show a memory-write toast with Undo and Manage actions.
 *
 * @param summary - The memory summary text to display.
 * @param onUndo - Callback invoked when user clicks "Undo" (should call delete IPC).
 * @param onManage - Callback invoked when user clicks "Manage" (should navigate to Settings > Memory).
 * @returns The toast ID from sonner (for programmatic dismissal).
 */
export function showMemoryWriteToast(
  summary: string,
  onUndo: () => void,
  onManage: () => void,
): string | number {
  const truncated =
    summary.length > 48 ? summary.slice(0, 48) + "..." : summary;

  return toast.custom(
    (id) => (
      <div
        className="flex items-center gap-2 h-[44px] bg-[var(--color-bg-raised)] border border-[var(--color-border-subtle)] rounded-lg px-4"
        style={{ borderLeft: "4px solid var(--color-accent)" }}
      >
        <BookmarkPlus className="w-4 h-4 text-[var(--color-success)] shrink-0" />
        <span className="flex-1 text-[13px] font-[450] text-[var(--color-fg-primary)] truncate">
          Saved: {truncated}
        </span>
        <span className="flex items-center gap-1 text-[13px] font-[450] shrink-0">
          <button
            className="text-[var(--color-accent)] hover:underline"
            onClick={() => {
              onUndo();
              toast.dismiss(id);
            }}
          >
            Undo
          </button>
          <span className="text-[var(--color-fg-secondary)]">&middot;</span>
          <button
            className="text-[var(--color-accent)] hover:underline"
            onClick={() => onManage()}
          >
            Manage
          </button>
        </span>
      </div>
    ),
    { duration: 6000 },
  );
}
