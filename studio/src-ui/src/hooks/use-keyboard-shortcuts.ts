/**
 * useKeyboardShortcuts -- global keyboard shortcuts for Phase 4 + Phase 7.
 *
 * Phase 4 shortcuts:
 * - **Cmd+Shift+O** -- create a new chat session via IPC
 * - **Cmd+F** -- focus the sidebar search input
 * - **Cmd+\\** -- toggle sidebar collapse/expand
 *
 * Phase 7 shortcuts (artifact pane):
 * - **Cmd+.** -- toggle artifact pane visibility
 * - **Cmd+W** -- close active artifact tab (only when pane visible + has active tab)
 * - **Cmd+1** through **Cmd+6** -- jump to nth visible tab
 * - **Cmd+Shift+P** -- toggle Preview/Code mode for active artifact
 * - **Cmd+Shift+D** -- detach active artifact to separate OS window
 *
 * All shortcuts call `preventDefault()` to avoid browser/OS default action
 * conflicts (T-04-20 mitigation). Cmd+W specifically must preventDefault
 * early to prevent Tauri window close. Cleanup on unmount prevents listener leaks.
 *
 * Does NOT conflict with existing Cmd+Enter (send) or Cmd+Shift+. (stop)
 * shortcuts wired in Composer.tsx.
 *
 * @module
 */
import { useEffect, useCallback } from "react";
import { useSessionStore } from "../stores/session-store";
import { useArtifactStore } from "../stores/artifact-store";
import type { SessionMetadata } from "../types/session";

interface ShortcutHandlers {
  /** Toggle sidebar collapse/expand. */
  onToggleSidebar: () => void;
  /** Focus the sidebar search input. */
  onFocusSearch: () => void;
  /** Toggle artifact pane visibility (Cmd+.). */
  onToggleArtifactPane?: () => void;
  /** Close active artifact tab (Cmd+W). */
  onCloseArtifactTab?: () => void;
  /** Jump to nth visible tab (Cmd+1..6). Index is 0-based. */
  onJumpToTab?: (index: number) => void;
  /** Toggle Preview/Code mode (Cmd+Shift+P). */
  onTogglePreviewCode?: () => void;
  /** Detach active artifact to separate window (Cmd+Shift+D). */
  onDetachArtifact?: () => void;
}

/**
 * Mount global keyboard shortcuts. Must be called once at the Shell level.
 */
export function useKeyboardShortcuts({
  onToggleSidebar,
  onFocusSearch,
  onToggleArtifactPane,
  onCloseArtifactTab,
  onJumpToTab,
  onTogglePreviewCode,
  onDetachArtifact,
}: ShortcutHandlers) {
  // ---------------------------------------------------------------------------
  // Cmd+Shift+O -- create new chat session
  // ---------------------------------------------------------------------------
  const createNewChat = useCallback(async () => {
    const { commands } = await import("../ipc/bindings");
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
  // Single keydown handler for all shortcuts
  // ---------------------------------------------------------------------------
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      // Cmd+Shift+O -- new chat
      if (e.metaKey && e.shiftKey && e.key === "O") {
        e.preventDefault();
        void createNewChat();
        return;
      }

      // Cmd+Shift+P -- toggle Preview/Code mode (Phase 7)
      if (e.metaKey && e.shiftKey && e.key === "P") {
        e.preventDefault();
        onTogglePreviewCode?.();
        return;
      }

      // Cmd+Shift+D -- detach active artifact to separate window (Phase 7)
      if (e.metaKey && e.shiftKey && e.key === "D") {
        e.preventDefault();
        onDetachArtifact?.();
        return;
      }

      // Cmd+F -- focus sidebar search
      if (e.metaKey && !e.shiftKey && e.key === "f") {
        e.preventDefault();
        onFocusSearch();
        return;
      }

      // Cmd+\ -- toggle sidebar
      if (e.metaKey && e.key === "\\") {
        e.preventDefault();
        onToggleSidebar();
        return;
      }

      // Cmd+. -- toggle artifact pane (Phase 7)
      if (e.metaKey && !e.shiftKey && e.key === ".") {
        e.preventDefault();
        onToggleArtifactPane?.();
        return;
      }

      // Cmd+W -- close active artifact tab (Phase 7)
      // Only intercept when pane is visible AND has an active tab;
      // otherwise let Tauri/OS handle the default Cmd+W behavior.
      if (e.metaKey && !e.shiftKey && e.key === "w") {
        const artStore = useArtifactStore.getState();
        if (onCloseArtifactTab && artStore.paneVisible && artStore.activeTabId) {
          e.preventDefault();
          onCloseArtifactTab();
        }
        return;
      }

      // Cmd+1 through Cmd+6 -- jump to nth visible tab (Phase 7)
      if (e.metaKey && !e.shiftKey && !e.altKey) {
        const num = parseInt(e.key, 10);
        if (num >= 1 && num <= 6 && onJumpToTab) {
          e.preventDefault();
          onJumpToTab(num - 1);
          return;
        }
      }
    };

    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [
    onToggleSidebar,
    onFocusSearch,
    createNewChat,
    onToggleArtifactPane,
    onCloseArtifactTab,
    onJumpToTab,
    onTogglePreviewCode,
    onDetachArtifact,
  ]);
}
