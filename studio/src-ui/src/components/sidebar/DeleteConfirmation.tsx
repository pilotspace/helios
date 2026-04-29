/**
 * DeleteConfirmation -- inline delete confirmation replacing the session row.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Replaces session row content in-place (same 32px height)
 * - Text: "Delete this chat?" in 12px / --fg-secondary
 * - Two buttons: [Delete] in --error color, [Cancel] in --fg-secondary
 * - role="alertdialog" per accessibility contract
 * - Auto-focuses Delete button on mount
 * - On Confirm: IPC deleteSession -> store removeSession -> onConfirm callback
 *
 * Security mitigations:
 * - T-04-18 (DoS): Inline confirmation prevents accidental deletion;
 *   requires explicit click on Delete button.
 *
 * NOTE: Rendered in-place (replacing row content) rather than below the row
 * because the virtualizer uses fixed 32px slots. Adding a row below would
 * require rebuilding the flat item list. In-place replacement is consistent
 * with the SessionRename pattern.
 */

import { useRef, useEffect, useCallback } from "react";
import { useSessionStore } from "../../stores/session-store";
import { removeMessageCache } from "../../hooks/use-session-list";

interface DeleteConfirmationProps {
  /** Session ID to delete. */
  sessionId: string;
  /** Called after successful deletion. */
  onConfirm: (id: string) => void;
  /** Called when user cancels deletion. */
  onCancel: () => void;
}

export function DeleteConfirmation({
  sessionId,
  onConfirm,
  onCancel,
}: DeleteConfirmationProps) {
  const deleteButtonRef = useRef<HTMLButtonElement>(null);

  // Auto-focus Delete button on mount for keyboard accessibility
  useEffect(() => {
    deleteButtonRef.current?.focus();
  }, []);

  const handleDelete = useCallback(async () => {
    try {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.deleteSession(sessionId);
      if (result.status === "ok") {
        useSessionStore.getState().removeSession(sessionId);
        removeMessageCache(sessionId);
        onConfirm(sessionId);
      } else {
        // IPC failure: cancel deletion, don't remove from store
        onCancel();
      }
    } catch {
      // Network/IPC error: cancel deletion
      onCancel();
    }
  }, [sessionId, onConfirm, onCancel]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onCancel();
      }
    },
    [onCancel],
  );

  return (
    <div
      role="alertdialog"
      aria-label="Confirm deletion"
      data-testid="delete-confirmation"
      onKeyDown={handleKeyDown}
      className="flex items-center w-full"
      style={{
        height: "32px",
        paddingLeft: "8px",
        paddingRight: "12px",
      }}
    >
      <span
        className="truncate flex-1"
        style={{
          fontSize: "12px",
          fontWeight: 400,
          color: "var(--color-fg-secondary)",
        }}
      >
        Delete this chat?
      </span>

      <div className="flex items-center gap-[8px]">
        <button
          ref={deleteButtonRef}
          type="button"
          onClick={() => void handleDelete()}
          className="outline-none"
          style={{
            fontSize: "12px",
            fontWeight: 500,
            color: "var(--color-error)",
            background: "none",
            border: "none",
            cursor: "pointer",
            padding: "2px 6px",
            borderRadius: "4px",
          }}
        >
          Delete
        </button>
        <button
          type="button"
          onClick={onCancel}
          className="outline-none"
          style={{
            fontSize: "12px",
            fontWeight: 500,
            color: "var(--color-fg-secondary)",
            background: "none",
            border: "none",
            cursor: "pointer",
            padding: "2px 6px",
            borderRadius: "4px",
          }}
        >
          Cancel
        </button>
      </div>
    </div>
  );
}
