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
 */

import { useState, useCallback } from "react";
import { SidebarHeader } from "../sidebar/SidebarHeader";
import { SessionList } from "../sidebar/SessionList";
import { useSessionList } from "../../hooks/use-session-list";
import { useSessionStore } from "../../stores/session-store";
import type { SessionMetadata } from "../../types/session";

export function Sidebar() {
  const [collapsed, setCollapsed] = useState(false);
  const { resumeSession } = useSessionList();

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

  // ---------------------------------------------------------------------------
  // Collapse toggle
  // ---------------------------------------------------------------------------
  const handleToggleCollapse = useCallback(() => {
    setCollapsed((prev) => !prev);
  }, []);

  return (
    <aside
      data-testid="sidebar"
      className="flex flex-col shrink-0 bg-[var(--color-bg-panel)] border-r border-[var(--color-border-subtle)] overflow-hidden"
      style={{
        width: collapsed
          ? "var(--layout-sidebar-collapsed)"
          : "var(--layout-sidebar)",
        transition: "width 300ms cubic-bezier(0.22, 1, 0.36, 1)",
      }}
    >
      {/* Sidebar header -- logo, new chat, collapse toggle */}
      <SidebarHeader
        collapsed={collapsed}
        onToggleCollapse={handleToggleCollapse}
        onNewChat={() => void handleNewChat()}
      />

      {/* Session list -- hidden when collapsed */}
      {!collapsed && (
        <SessionList onSelect={handleSelectSession} />
      )}
    </aside>
  );
}
