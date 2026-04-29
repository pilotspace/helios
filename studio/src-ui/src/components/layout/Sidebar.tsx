/**
 * Sidebar -- session sidebar with header, virtualized list, and collapse toggle.
 *
 * Replaces the Phase 2 placeholder with the real session sidebar:
 * - SidebarHeader at top (logo, new chat button, collapse toggle)
 * - SessionList fills remaining space (virtualized via @tanstack/react-virtual)
 * - Collapse to 56px icon rail / expand to 280px with 300ms easeOutQuint
 *
 * New chat handler: calls `commands.createSession(null)` via IPC and adds
 * the returned session metadata to the store.
 *
 * Session select handler: wired to `resumeSession` from `useSessionList`
 * which dispatches StoredMessage[] into the message store by role.
 *
 * Phase 4 Plan 07: collapsed state lifted to Shell for keyboard shortcut
 * control. Props: collapsed, onToggleCollapse, searchRef.
 */

import { useCallback } from "react";
import { SidebarHeader } from "../sidebar/SidebarHeader";
import { SessionList } from "../sidebar/SessionList";
import { SidebarToggle } from "../sidebar/SidebarToggle";
import { FileTreePanel } from "../sidebar/FileTreePanel";
import { useSessionList } from "../../hooks/use-session-list";
import { useSessionStore } from "../../stores/session-store";
import { useWorkspaceStore } from "../../stores/workspace-store";
import { SessionSkeleton } from "../ui/skeleton";
import type { SessionMetadata } from "../../types/session";

interface SidebarProps {
  /** Whether the sidebar is collapsed to icon rail. */
  collapsed: boolean;
  /** Toggle sidebar collapse/expand -- controlled by Shell. */
  onToggleCollapse: () => void;
  /** Ref to the search input for Cmd+F focus -- threaded to SessionSearch. */
  searchRef: React.RefObject<HTMLInputElement | null>;
  /** Open the settings overlay -- Phase 5 temporary. */
  onOpenSettings?: () => void;
  /** Override expanded width in pixels (from settings-store). */
  width?: number;
}

export function Sidebar({ collapsed, onToggleCollapse, searchRef, onOpenSettings, width }: SidebarProps) {
  const { resumeSession, loading } = useSessionList();
  const sidebarMode = useWorkspaceStore((s) => s.sidebarMode);
  const setSidebarMode = useWorkspaceStore((s) => s.setSidebarMode);

  // ---------------------------------------------------------------------------
  // New chat handler -- creates a session via IPC and adds to store
  // ---------------------------------------------------------------------------
  const handleNewChat = useCallback(async () => {
    const { commands } = await import("../../ipc/bindings");
    const result = await commands.createSession(null);
    if (result.status === "ok") {
      const meta: SessionMetadata = {
        id: result.data.id,
        title: result.data.title,
        pinned: result.data.pinned,
        createdAt: result.data.created_at,
        updatedAt: result.data.updated_at,
        projectId: result.data.project_id,
        parentSessionId: result.data.parent_session_id,
      };
      useSessionStore.getState().addSession(meta);
    }
  }, []);

  // ---------------------------------------------------------------------------
  // Session select handler -- wired to resumeSession from useSessionList
  // ---------------------------------------------------------------------------
  const handleSelectSession = useCallback(
    (id: string) => {
      void resumeSession(id);
    },
    [resumeSession],
  );

  return (
    <aside
      data-testid="sidebar"
      aria-label="Conversation history"
      className="flex flex-col shrink-0 h-full bg-[var(--color-bg-panel)] border-r border-[var(--color-border-subtle)] overflow-hidden"
      style={{
        width: collapsed
          ? "var(--layout-sidebar-collapsed)"
          : width ? `${width}px` : "var(--layout-sidebar)",
        transition: "width 300ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    >
      {/* Sidebar header -- logo, new chat, collapse toggle */}
      <SidebarHeader
        collapsed={collapsed}
        onToggleCollapse={onToggleCollapse}
        onNewChat={() => void handleNewChat()}
        onOpenSettings={onOpenSettings}
      />

      {/* Panel toggle -- hidden when collapsed */}
      {!collapsed && (
        <SidebarToggle mode={sidebarMode} onModeChange={setSidebarMode} />
      )}

      {/* Panel content -- hidden when collapsed */}
      {!collapsed && (
        sidebarMode === "agent"
          ? (loading ? <SessionSkeleton /> : <SessionList onSelect={handleSelectSession} searchRef={searchRef} />)
          : <FileTreePanel />
      )}
    </aside>
  );
}
