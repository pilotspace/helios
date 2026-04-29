/**
 * SessionContextMenu -- right-click context menu for session rows.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Background: --bg-raised, border --border-subtle, rounded 8px
 * - Items: 13px / 400 / --fg-primary, hover --bg-panel
 * - 150ms easeOutQuint open animation per motion contract
 *
 * Menu items (in order per UI-SPEC):
 * 1. Rename
 * 2. Pin / Unpin conversation
 * 3. separator
 * 4. Fork session
 * 5. Export (wired -- SET-07)
 * 6. separator
 * 7. Delete (destructive color)
 *
 * Security mitigations:
 * - T-04-19 (Elevation): All actions go through IPC which validates ownership.
 *   No privilege escalation possible in single-user desktop app (accepted risk).
 */

import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuTrigger,
  ContextMenuSeparator,
} from "@/components/ui/context-menu";

interface SessionContextMenuProps {
  /** Wrap around the session row element. */
  children: React.ReactNode;
  /** Session ID for this context menu. */
  sessionId: string;
  /** Whether the session is currently pinned. */
  pinned: boolean;
  /** Called when user selects "Rename". */
  onRename: () => void;
  /** Called when user selects "Pin/Unpin". */
  onPin: () => void;
  /** Called when user selects "Fork session". */
  onFork: () => void;
  /** Called when user selects "Export". */
  onExport: () => void;
  /** Called when user selects "Delete". */
  onDelete: () => void;
}

export function SessionContextMenu({
  children,
  sessionId: _sessionId,
  pinned,
  onRename,
  onPin,
  onFork,
  onExport,
  onDelete,
}: SessionContextMenuProps) {
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>{children}</ContextMenuTrigger>
      <ContextMenuContent
        data-testid="session-context-menu"
        className="min-w-[160px]"
        style={{
          backgroundColor: "var(--color-bg-raised)",
          border: "1px solid var(--color-border-subtle)",
          borderRadius: "8px",
          animationDuration: "150ms",
          animationTimingFunction: "cubic-bezier(0.22, 1, 0.36, 1)",
        }}
      >
        <ContextMenuItem
          onSelect={onRename}
          style={{
            fontSize: "13px",
            fontWeight: 400,
            color: "var(--color-fg-primary)",
          }}
        >
          Rename
        </ContextMenuItem>

        <ContextMenuItem
          onSelect={onPin}
          style={{
            fontSize: "13px",
            fontWeight: 400,
            color: "var(--color-fg-primary)",
          }}
        >
          {pinned ? "Unpin conversation" : "Pin conversation"}
        </ContextMenuItem>

        <ContextMenuSeparator />

        <ContextMenuItem
          onSelect={onFork}
          style={{
            fontSize: "13px",
            fontWeight: 400,
            color: "var(--color-fg-primary)",
          }}
        >
          Fork session
        </ContextMenuItem>

        <ContextMenuItem
          onSelect={onExport}
          style={{
            fontSize: "13px",
            fontWeight: 400,
            color: "var(--color-fg-primary)",
          }}
        >
          Export
        </ContextMenuItem>

        <ContextMenuSeparator />

        <ContextMenuItem
          onSelect={onDelete}
          variant="destructive"
          style={{
            fontSize: "13px",
            fontWeight: 400,
          }}
        >
          Delete
        </ContextMenuItem>
      </ContextMenuContent>
    </ContextMenu>
  );
}
