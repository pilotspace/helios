/**
 * SessionRename -- inline rename input that replaces the session title.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Inline `<input>` replacing the truncated title in the same 32px row
 * - Font: 13px / 400 / --fg-primary
 * - Border: 1px --border-strong on focus, rounded 6px
 * - Auto-focuses and selects all text on mount
 * - Enter: confirms rename (calls onConfirm + IPC renameSession)
 * - Escape: cancels rename (restores original title)
 * - Blur: confirms rename (click outside = confirm)
 * - Appears instantly (0ms) per motion contract
 *
 * Security mitigations:
 * - T-04-17 (Tampering): Rename confirms via Enter/blur; Escape cancels.
 *   IPC validates session exists on the backend.
 *
 * Double-commit prevention:
 * - Uses a `committedRef` to prevent double IPC calls when Enter triggers
 *   blur (which would fire onConfirm twice).
 */

import { useState, useRef, useEffect, useCallback } from "react";

interface SessionRenameProps {
  /** Session ID to rename. */
  sessionId: string;
  /** Current title to pre-fill the input. */
  currentTitle: string;
  /** Called on successful rename (Enter or blur). */
  onConfirm: (id: string, title: string) => void;
  /** Called on cancel (Escape). */
  onCancel: () => void;
}

export function SessionRename({
  sessionId,
  currentTitle,
  onConfirm,
  onCancel,
}: SessionRenameProps) {
  const [value, setValue] = useState(currentTitle);
  const inputRef = useRef<HTMLInputElement>(null);
  const committedRef = useRef(false);

  // Auto-focus and select all text on mount
  useEffect(() => {
    const input = inputRef.current;
    if (input) {
      input.focus();
      input.select();
    }
  }, []);

  const handleConfirm = useCallback(async () => {
    // Prevent double-commit (Enter then blur)
    if (committedRef.current) return;
    committedRef.current = true;

    const trimmed = value.trim();
    if (trimmed === "" || trimmed === currentTitle) {
      onCancel();
      return;
    }

    try {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.renameSession(sessionId, trimmed);
      if (result.status === "ok") {
        onConfirm(sessionId, trimmed);
      } else {
        // IPC failure: revert to original title
        onCancel();
      }
    } catch {
      // Network/IPC error: revert to original title
      onCancel();
    }
  }, [value, currentTitle, sessionId, onConfirm, onCancel]);

  const handleCancel = useCallback(() => {
    if (committedRef.current) return;
    committedRef.current = true;
    onCancel();
  }, [onCancel]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLInputElement>) => {
      if (e.key === "Enter") {
        e.preventDefault();
        void handleConfirm();
      } else if (e.key === "Escape") {
        e.preventDefault();
        handleCancel();
      }
    },
    [handleConfirm, handleCancel],
  );

  const handleBlur = useCallback(() => {
    void handleConfirm();
  }, [handleConfirm]);

  return (
    <input
      ref={inputRef}
      type="text"
      value={value}
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={handleKeyDown}
      onBlur={handleBlur}
      aria-label="Rename conversation"
      data-testid="session-rename"
      className="flex-1 min-w-0 outline-none"
      style={{
        fontSize: "13px",
        fontWeight: 400,
        color: "var(--color-fg-primary)",
        backgroundColor: "transparent",
        border: "1px solid var(--color-border-strong)",
        borderRadius: "6px",
        padding: "2px 6px",
        height: "24px",
      }}
    />
  );
}
