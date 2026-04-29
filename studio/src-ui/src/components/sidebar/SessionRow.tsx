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
 * Interaction wiring (Plan 06):
 * - Right-click: opens SessionContextMenu with Rename/Pin/Fork/Export/Delete
 * - Pencil icon click or double-click title: inline SessionRename
 * - Pin icon: toggles pin via IPC + store
 * - Delete from context menu: inline DeleteConfirmation replaces row content
 * - Fork from context menu: creates new session via IPC + store
 */

import { useState, useCallback, memo } from "react";
import { Pencil, Pin, MoreHorizontal } from "lucide-react";
import type { SessionMetadata } from "../../types/session";
import { SessionContextMenu } from "./SessionContextMenu";
import { SessionRename } from "./SessionRename";
import { DeleteConfirmation } from "./DeleteConfirmation";
import { ExportDialog } from "../chat/ExportDialog";
import { useSessionStore } from "../../stores/session-store";
import { useAgentStore } from "../../stores/agent-store";

interface SessionRowProps {
  /** Session metadata for this row. */
  session: SessionMetadata;
  /** Whether this row represents the currently active session. */
  isActive: boolean;
  /** Called when user clicks the row to select/resume this session. */
  onSelect: (id: string) => void;
}

export const SessionRow = memo(function SessionRow({
  session,
  isActive,
  onSelect,
}: SessionRowProps) {
  const [isRenaming, setIsRenaming] = useState(false);
  const [isDeleting, setIsDeleting] = useState(false);
  const [isExporting, setIsExporting] = useState(false);
  const agentRunning = useAgentStore((s) => s.agentRunning);
  const isSideChat = useSessionStore((s) => s.sideChatSessionId === session.id);
  const isStreaming = isActive && agentRunning;

  // ---------------------------------------------------------------------------
  // Pin handler -- IPC first, then optimistic store update
  // ---------------------------------------------------------------------------
  const handlePin = useCallback(async () => {
    try {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.pinSession(session.id);
      if (result.status === "ok") {
        useSessionStore.getState().pinSession(session.id);
      }
    } catch {
      // Silently fail -- pin is non-critical
    }
  }, [session.id]);

  // ---------------------------------------------------------------------------
  // Fork handler -- IPC is source of truth; store provides instant UI feedback
  // ---------------------------------------------------------------------------
  const handleFork = useCallback(async () => {
    try {
      const { commands } = await import("../../ipc/bindings");
      const result = await commands.forkSession(session.id, 0);
      if (result.status === "ok") {
        useSessionStore.getState().addSession({
          id: result.data.id,
          title: result.data.title,
          pinned: result.data.pinned,
          createdAt: result.data.created_at,
          updatedAt: result.data.updated_at,
          projectId: result.data.project_id,
          parentSessionId: result.data.parent_session_id,
        });
      }
    } catch {
      // Silently fail -- fork error would be surfaced by IPC error event
    }
  }, [session.id]);

  // ---------------------------------------------------------------------------
  // Delete confirmation state
  // ---------------------------------------------------------------------------
  if (isDeleting) {
    return (
      <DeleteConfirmation
        sessionId={session.id}
        onConfirm={() => setIsDeleting(false)}
        onCancel={() => setIsDeleting(false)}
      />
    );
  }

  // ---------------------------------------------------------------------------
  // Main row content wrapped in context menu
  // ---------------------------------------------------------------------------
  return (
    <SessionContextMenu
      sessionId={session.id}
      pinned={session.pinned}
      onRename={() => setIsRenaming(true)}
      onPin={() => void handlePin()}
      onFork={() => void handleFork()}
      onExport={() => setIsExporting(true)}
      onDelete={() => setIsDeleting(true)}
    >
      <button
        type="button"
        data-testid="session-row"
        aria-current={isActive ? "page" : undefined}
        onClick={() => onSelect(session.id)}
        onDoubleClick={(e) => {
          e.preventDefault();
          setIsRenaming(true);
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
        {/* Status dot — pulsing green when streaming, static green when active */}
        {(isStreaming || isActive) && !isRenaming && (
          <span
            className={`shrink-0 rounded-full ${isStreaming ? "animate-pulse" : ""}`}
            style={{
              width: "6px",
              height: "6px",
              marginRight: "6px",
              backgroundColor: isStreaming ? "#5FB580" : "var(--color-accent)",
            }}
            aria-hidden="true"
          />
        )}

        {/* Title text or inline rename input */}
        {isRenaming ? (
          <SessionRename
            sessionId={session.id}
            currentTitle={session.title}
            onConfirm={(id, title) => {
              useSessionStore.getState().renameSession(id, title);
              setIsRenaming(false);
            }}
            onCancel={() => setIsRenaming(false)}
          />
        ) : (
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
        )}

        {/* Side chat badge */}
        {isSideChat && !isRenaming && (
          <span
            className="shrink-0 font-mono rounded-[3px] px-[4px]"
            style={{
              fontSize: "9px",
              color: "var(--color-fg-tertiary)",
              backgroundColor: "var(--color-bg-deep)",
              border: "1px solid var(--color-border-subtle)",
              marginRight: "4px",
            }}
          >
            side
          </span>
        )}

        {/* Action icons -- hidden by default, revealed on hover */}
        {!isRenaming && (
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
                setIsRenaming(true);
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
                void handlePin();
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
                // Context menu is handled by the ContextMenuTrigger wrapper
              }}
              className="flex items-center justify-center text-[var(--color-fg-secondary)] hover:text-[var(--color-fg-primary)]"
              style={{ width: "16px", height: "16px" }}
            >
              <MoreHorizontal size={14} strokeWidth={1.5} />
            </span>
          </div>
        )}
      </button>

      {/* Export dialog -- opened from context menu */}
      {isExporting && (
        <ExportDialog
          open={isExporting}
          onOpenChange={setIsExporting}
          sessionId={session.id}
        />
      )}
    </SessionContextMenu>
  );
});
