/**
 * SessionRow -- single session entry in the sidebar list.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Height: 32px; left padding 8px, right padding 12px
 * - Title: 13px / weight 400 / truncate with ellipsis
 * - Inactive: --fg-secondary title
 * - Hovered: --fg-primary title, reveal action icons (pencil, pin, ellipsis)
 * - Active: 3px --accent left border, --accent-weak bg, --fg-primary title
 * - Focus: 2px --border-strong outline
 * - Hover reveal: 150ms easeOutQuint transition on icon opacity
 *
 * Action icon callbacks (onRename, onPin, onContextMenu) are optional --
 * wired in Plan 06 (context menus). For now they are passed through as
 * optional props; if absent the icons are decorative.
 */

import { Pencil, Pin, MoreHorizontal } from "lucide-react";
import type { SessionMetadata } from "../../types/session";

interface SessionRowProps {
  /** Session metadata for this row. */
  session: SessionMetadata;
  /** Whether this row represents the currently active session. */
  isActive: boolean;
  /** Called when user clicks the row to select/resume this session. */
  onSelect: (id: string) => void;
  /** Called when user clicks the rename (pencil) icon. Wired in Plan 06. */
  onRename?: (id: string) => void;
  /** Called when user clicks the pin icon. Wired in Plan 06. */
  onPin?: (id: string) => void;
  /** Called when user right-clicks or clicks the ellipsis icon. Wired in Plan 06. */
  onContextMenu?: (id: string, event: React.MouseEvent) => void;
}

export function SessionRow({
  session,
  isActive,
  onSelect,
  onRename,
  onPin,
  onContextMenu,
}: SessionRowProps) {
  return (
    <button
      type="button"
      data-testid="session-row"
      aria-current={isActive ? "page" : undefined}
      onClick={() => onSelect(session.id)}
      onContextMenu={(e) => {
        e.preventDefault();
        onContextMenu?.(session.id, e);
      }}
      className="group relative flex items-center w-full text-left outline-none"
      style={{
        height: "32px",
        paddingLeft: isActive ? "5px" : "8px",
        paddingRight: "12px",
        borderLeft: isActive ? "3px solid var(--color-accent)" : "3px solid transparent",
        backgroundColor: isActive ? "var(--color-accent-weak)" : "transparent",
        cursor: "pointer",
      }}
    >
      {/* Title text -- truncated with ellipsis */}
      <span
        className="truncate flex-1"
        style={{
          fontSize: "13px",
          fontWeight: 400,
          color: isActive
            ? "var(--color-fg-primary)"
            : "var(--color-fg-secondary)",
          transition: "color 150ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        <span className="group-hover:text-[var(--color-fg-primary)]">
          {session.title}
        </span>
      </span>

      {/* Action icons -- hidden by default, revealed on hover */}
      <div
        className="flex items-center gap-[4px] opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100"
        style={{
          transition: "opacity 150ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        <span
          role="button"
          tabIndex={-1}
          aria-label="Rename session"
          onClick={(e) => {
            e.stopPropagation();
            onRename?.(session.id);
          }}
          className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
          style={{ width: "16px", height: "16px" }}
        >
          <Pencil size={14} strokeWidth={1.5} />
        </span>
        <span
          role="button"
          tabIndex={-1}
          aria-label={session.pinned ? "Unpin session" : "Pin session"}
          onClick={(e) => {
            e.stopPropagation();
            onPin?.(session.id);
          }}
          className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
          style={{ width: "16px", height: "16px" }}
        >
          <Pin size={14} strokeWidth={1.5} />
        </span>
        <span
          role="button"
          tabIndex={-1}
          aria-label="More options"
          onClick={(e) => {
            e.stopPropagation();
            onContextMenu?.(session.id, e);
          }}
          className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
          style={{ width: "16px", height: "16px" }}
        >
          <MoreHorizontal size={14} strokeWidth={1.5} />
        </span>
      </div>
    </button>
  );
}
