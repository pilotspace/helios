/**
 * MemoryRow -- single memory entry row in the Settings Memory panel.
 *
 * Supports three states:
 * 1. Default: truncated text + metadata with bi-temporal tooltip + hover delete
 * 2. Editing: inline Textarea, save on blur/Enter, cancel on Escape
 * 3. Delete confirmation: inline "Delete this memory?" with destructive action
 *
 * Per UI-SPEC Component 5 (MEM-S06):
 * - Row height: 44px, 1px --border-subtle bottom divider
 * - Hover: --bg-raised background, Trash2 icon appears (120ms opacity)
 * - Delete confirm: 200ms height transition, inline (not modal)
 *
 * Copywriting contract:
 * - Delete confirmation: "Delete this memory?"
 * - Buttons: "Delete" (destructive) + "Cancel"
 */
import { useState, useCallback, useRef, useEffect } from "react";
import { Trash2 } from "lucide-react";
import { Textarea } from "@/components/ui/textarea";
import { Button } from "@/components/ui/button";
import { BiTemporalTooltip } from "../memory/BiTemporalTooltip";
import type { MemoryEntry } from "../../types/memory";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface MemoryRowProps {
  /** Memory entry data. */
  entry: MemoryEntry;
  /** Callback to delete this entry. */
  onDelete: (id: string) => void;
  /** Callback to update this entry's content. */
  onUpdate: (id: string, content: string) => void;
}

// ---------------------------------------------------------------------------
// Relative date formatter
// ---------------------------------------------------------------------------

function formatRelativeDate(ms: number): string {
  const now = Date.now();
  const diff = now - ms;
  const seconds = Math.floor(diff / 1000);
  const minutes = Math.floor(seconds / 60);
  const hours = Math.floor(minutes / 60);
  const days = Math.floor(hours / 24);

  if (days > 30) {
    const months = Math.floor(days / 30);
    return `${String(months)} month${months !== 1 ? "s" : ""} ago`;
  }
  if (days > 0) return `${String(days)} day${days !== 1 ? "s" : ""} ago`;
  if (hours > 0) return `${String(hours)} hour${hours !== 1 ? "s" : ""} ago`;
  if (minutes > 0) return `${String(minutes)} min${minutes !== 1 ? "s" : ""} ago`;
  return "just now";
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

type RowState = "default" | "editing" | "confirm-delete";

export function MemoryRow({ entry, onDelete, onUpdate }: MemoryRowProps) {
  const [state, setState] = useState<RowState>("default");
  const [editContent, setEditContent] = useState(entry.content);
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  // Focus textarea when entering edit mode
  useEffect(() => {
    if (state === "editing" && textareaRef.current) {
      textareaRef.current.focus();
      textareaRef.current.setSelectionRange(
        editContent.length,
        editContent.length,
      );
    }
  }, [state, editContent.length]);

  const handleStartEdit = useCallback(() => {
    setEditContent(entry.content);
    setState("editing");
  }, [entry.content]);

  const handleSave = useCallback(() => {
    const trimmed = editContent.trim();
    if (trimmed !== "" && trimmed !== entry.content) {
      onUpdate(entry.id, trimmed);
    }
    setState("default");
  }, [editContent, entry.content, entry.id, onUpdate]);

  const handleCancel = useCallback(() => {
    setEditContent(entry.content);
    setState("default");
  }, [entry.content]);

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
      if (e.key === "Enter" && !e.shiftKey) {
        e.preventDefault();
        handleSave();
      } else if (e.key === "Escape") {
        e.preventDefault();
        handleCancel();
      }
    },
    [handleSave, handleCancel],
  );

  const handleConfirmDelete = useCallback(() => {
    onDelete(entry.id);
    setState("default");
  }, [entry.id, onDelete]);

  // -------------------------------------------------------------------------
  // Delete confirmation state
  // -------------------------------------------------------------------------

  if (state === "confirm-delete") {
    return (
      <div
        className="border-b border-[var(--color-border-subtle)] px-[16px] flex items-center justify-between"
        style={{
          minHeight: "44px",
          transition:
            "max-height 200ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        <span
          style={{
            fontSize: "13px",
            fontWeight: 450,
            color: "var(--color-fg-primary)",
          }}
        >
          Delete this memory?
        </span>
        <div className="flex items-center gap-[8px]">
          <Button
            variant="destructive"
            size="sm"
            onClick={handleConfirmDelete}
            style={{ fontSize: "13px", fontWeight: 600 }}
          >
            Delete
          </Button>
          <button
            type="button"
            onClick={() => setState("default")}
            style={{
              fontSize: "13px",
              fontWeight: 450,
              color: "var(--color-fg-secondary)",
              background: "none",
              border: "none",
              cursor: "pointer",
              padding: 0,
            }}
          >
            Cancel
          </button>
        </div>
      </div>
    );
  }

  // -------------------------------------------------------------------------
  // Editing state
  // -------------------------------------------------------------------------

  if (state === "editing") {
    return (
      <div
        className="border-b border-[var(--color-border-subtle)] px-[16px] py-[8px]"
        style={{
          transition:
            "max-height 200ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        <Textarea
          ref={textareaRef}
          value={editContent}
          onChange={(e: React.ChangeEvent<HTMLTextAreaElement>) =>
            setEditContent(e.target.value)
          }
          onKeyDown={handleKeyDown}
          onBlur={handleSave}
          className="bg-[var(--color-bg-raised)] border-[var(--color-border-subtle)] text-[var(--color-fg-primary)] resize-none"
          style={{
            fontSize: "15px",
            fontWeight: 400,
            lineHeight: 1.55,
            minHeight: "44px",
          }}
          rows={2}
        />
        <div
          className="flex items-center gap-[8px] mt-[4px]"
          style={{
            fontSize: "11px",
            color: "var(--color-fg-tertiary)",
          }}
        >
          <span>Enter to save</span>
          <span aria-hidden="true">&middot;</span>
          <span>Esc to cancel</span>
        </div>
      </div>
    );
  }

  // -------------------------------------------------------------------------
  // Default state
  // -------------------------------------------------------------------------

  return (
    <div
      className="group border-b border-[var(--color-border-subtle)] px-[16px] flex items-start justify-between cursor-pointer hover:bg-[var(--color-bg-raised)]"
      style={{
        minHeight: "44px",
        paddingTop: "8px",
        paddingBottom: "8px",
        transition:
          "background-color 80ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    >
      {/* Left: content + metadata */}
      <div
        className="flex-1 min-w-0 mr-[8px]"
        onClick={handleStartEdit}
        onKeyDown={(e: React.KeyboardEvent<HTMLDivElement>) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            handleStartEdit();
          }
        }}
        role="button"
        tabIndex={0}
        aria-label={`Edit memory: ${entry.content.slice(0, 50)}`}
      >
        {/* Entry text -- truncated to 2 lines */}
        <div
          style={{
            fontSize: "15px",
            fontWeight: 400,
            lineHeight: 1.55,
            color: "var(--color-fg-primary)",
            display: "-webkit-box",
            WebkitLineClamp: 2,
            WebkitBoxOrient: "vertical",
            overflow: "hidden",
            textOverflow: "ellipsis",
          }}
        >
          {entry.content}
        </div>

        {/* Metadata with bi-temporal tooltip */}
        <BiTemporalTooltip
          validTime={entry.valid_time}
          transactionTime={entry.transaction_time}
          supersededAt={entry.superseded_at}
        >
          <span
            style={{
              fontSize: "11px",
              fontWeight: 400,
              lineHeight: 1.3,
              color: "var(--color-fg-secondary)",
              cursor: "default",
            }}
          >
            Added {formatRelativeDate(entry.transaction_time)}
          </span>
        </BiTemporalTooltip>
      </div>

      {/* Right: delete button (visible on hover) */}
      <button
        type="button"
        onClick={(e: React.MouseEvent) => {
          e.stopPropagation();
          setState("confirm-delete");
        }}
        className="shrink-0 flex items-center justify-center opacity-0 group-hover:opacity-100"
        style={{
          width: "44px",
          height: "44px",
          background: "none",
          border: "none",
          cursor: "pointer",
          color: "var(--color-fg-secondary)",
          transition:
            "opacity 120ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
        aria-label={`Delete memory: ${entry.content.slice(0, 50)}`}
      >
        <Trash2 size={16} strokeWidth={1.5} />
      </button>
    </div>
  );
}
