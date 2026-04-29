/**
 * useKeyboardShortcuts -- global keyboard shortcuts for Phase 4 + Phase 7 + Phase 10 + Phase 12.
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
 * Phase 10 shortcuts (agent surface):
 * - **Cmd+Shift+Z** -- open rewind menu targeting latest checkpoint (AGT-08)
 *
 * Phase 12 shortcuts (settings + palette):
 * - **Cmd+,** -- open settings panel (SET-03)
 * - **Cmd+K** -- open command palette (SET-01)
 * - **?** -- open keyboard shortcut overlay (SET-02); guarded: no-op inside text inputs
 *
 * All shortcuts call `preventDefault()` to avoid browser/OS default action
 * conflicts (T-04-20 mitigation). Cmd+W specifically must preventDefault
 * early to prevent Tauri window close. Cleanup on unmount prevents listener leaks.
 *
 * Does NOT conflict with existing Cmd+Enter (send) or Cmd+Shift+. (stop)
 * shortcuts wired in Composer.tsx.
 *
 * NOTE: Shift+Tab (permission mode cycling, AGT-01) is handled inline in
 * Composer.tsx by Plan 10-06 — it is NOT present in this file.
 *
 * @module
 */
import { useEffect, useCallback } from "react";
import { useSessionStore } from "../stores/session-store";
import { useArtifactStore } from "../stores/artifact-store";
import { useAgentStore } from "../stores/agent-store";
import { useSettingsStore } from "../stores/settings-store";
import { useModelStore } from "../stores/model-store";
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
  /**
   * Open rewind menu (Cmd+Shift+Z, Phase 10 AGT-08).
   * Called only when at least one checkpoint exists in agent-store.
   * The handler receives the latest checkpoint ID for menu anchoring.
   */
  onRewind?: (latestCheckpointId: string) => void;
  /**
   * Open the settings panel (Cmd+,, Phase 12 SET-03).
   */
  onOpenSettings?: () => void;
  /**
   * Open the command palette (Cmd+K, Phase 12 SET-01).
   */
  onOpenPalette?: () => void;
  /**
   * Open the keyboard shortcut overlay (?, Phase 12 SET-02).
   * Guarded: no-op when focus is inside a text input or textarea.
   */
  onOpenShortcuts?: () => void;
  /**
   * Toggle side chat panel (Cmd+;, GAP-A1).
   */
  onToggleSideChat?: () => void;
  /**
   * Toggle Focus View — show only prompts + final responses (Ctrl+O, GAP-A6).
   */
  onToggleFocusView?: () => void;
  /**
   * Toggle sidebar mode between Agent and Files panels (Cmd+Shift+E, Phase 14a).
   */
  onToggleSidebarMode?: () => void;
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
  onRewind,
  onOpenSettings,
  onOpenPalette,
  onOpenShortcuts,
  onToggleSideChat,
  onToggleFocusView,
  onToggleSidebarMode,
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

      // Cmd+Shift+E -- toggle sidebar mode Agent/Files (Phase 14a)
      if (e.metaKey && e.shiftKey && e.key === "E") {
        e.preventDefault();
        onToggleSidebarMode?.();
        return;
      }

      // Cmd+Shift+P -- toggle Preview/Code mode (Phase 7)
      if (e.metaKey && e.shiftKey && e.key === "P") {
        e.preventDefault();
        onTogglePreviewCode?.();
        return;
      }

      // Cmd+P -- toggle model picker dropdown (matches Claude Desktop Meta+P)
      if (e.metaKey && !e.shiftKey && e.key === "p") {
        e.preventDefault();
        useModelStore.getState().togglePicker();
        return;
      }

      // Cmd+Shift+D -- detach active artifact to separate window (Phase 7)
      if (e.metaKey && e.shiftKey && e.key === "D") {
        e.preventDefault();
        onDetachArtifact?.();
        return;
      }

      // Cmd+Shift+Z -- open rewind menu at latest checkpoint (Phase 10, AGT-08)
      if (e.metaKey && e.shiftKey && e.key === "Z") {
        e.preventDefault();
        if (onRewind) {
          const checkpoints = useAgentStore.getState().checkpoints;
          if (checkpoints.length > 0) {
            const latest = checkpoints[checkpoints.length - 1]!;
            onRewind(latest.id);
          }
        }
        return;
      }

      // Cmd+; -- toggle side chat (GAP-A1, matches Claude Code ⌘+;)
      if (e.metaKey && !e.shiftKey && e.key === ";") {
        e.preventDefault();
        onToggleSideChat?.();
        return;
      }

      // Ctrl+O -- toggle Focus View (GAP-A6, matches Claude Code Ctrl+O)
      if (e.ctrlKey && !e.metaKey && !e.shiftKey && e.key === "o") {
        e.preventDefault();
        onToggleFocusView?.();
        return;
      }

      // Alt+T -- toggle extended thinking (GAP-A12, matches Claude Code Alt+T)
      if (e.altKey && !e.metaKey && !e.ctrlKey && e.key === "t") {
        e.preventDefault();
        useSettingsStore.getState().toggleExtendedThinking();
        return;
      }

      // Cmd+, -- open settings panel (Phase 12, SET-03)
      if (e.metaKey && !e.shiftKey && e.key === ",") {
        e.preventDefault();
        onOpenSettings?.();
        return;
      }

      // Cmd+K -- open command palette (Phase 12, SET-01)
      if (e.metaKey && !e.shiftKey && e.key === "k") {
        e.preventDefault();
        onOpenPalette?.();
        return;
      }

      // ? -- open keyboard shortcut overlay (Phase 12, SET-02)
      // Guard: no-op when focus is inside a text input or textarea (T-12-16 mitigation)
      if (!e.metaKey && !e.ctrlKey && !e.altKey && e.key === "?") {
        if (
          e.target instanceof HTMLInputElement ||
          e.target instanceof HTMLTextAreaElement
        ) {
          return;
        }
        e.preventDefault();
        onOpenShortcuts?.();
        return;
      }

      // Cmd+[ -- switch to previous session
      if (e.metaKey && !e.shiftKey && e.key === "[") {
        e.preventDefault();
        const store = useSessionStore.getState();
        const sessions = store.sessions;
        const idx = sessions.findIndex((s) => s.id === store.activeSessionId);
        if (idx > 0) {
          const prev = sessions[idx - 1];
          if (prev) store.setActiveSession(prev.id);
        }
        return;
      }

      // Cmd+] -- switch to next session
      if (e.metaKey && !e.shiftKey && e.key === "]") {
        e.preventDefault();
        const store = useSessionStore.getState();
        const sessions = store.sessions;
        const idx = sessions.findIndex((s) => s.id === store.activeSessionId);
        if (idx >= 0 && idx < sessions.length - 1) {
          const next = sessions[idx + 1];
          if (next) store.setActiveSession(next.id);
        }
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
    onRewind,
    onOpenSettings,
    onOpenPalette,
    onOpenShortcuts,
    onToggleSidebarMode,
  ]);
}
