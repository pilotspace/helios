/**
 * useIncognito -- hook for toggling and reading per-session incognito state.
 *
 * Reads incognito status from the session store and provides a toggle
 * that updates both frontend state and backend via IPC
 * (memoryToggleIncognito from Plan 09-04).
 *
 * When incognito is ON for the active session:
 * - Memory reads are suppressed (no citation chips)
 * - Memory writes are suppressed (no toast fires)
 * - Composer shows ghost icon + gray border + tinted background
 */
import { useCallback } from "react";
import { useSessionStore } from "../stores/session-store";
import { commands } from "../ipc/bindings";

export function useIncognito() {
  const activeSessionId = useSessionStore((s) => s.activeSessionId);
  const incognitoSessions = useSessionStore((s) => s.incognitoSessions);
  const toggleIncognito = useSessionStore((s) => s.toggleIncognito);

  const isIncognito = activeSessionId
    ? incognitoSessions.has(activeSessionId)
    : false;

  const toggle = useCallback(() => {
    if (activeSessionId) {
      toggleIncognito(activeSessionId);
      // Sync to backend -- fire-and-forget with error swallow
      // (frontend is optimistic; backend is enforcement point per T-09-03)
      commands.memoryToggleIncognito(activeSessionId).catch(() => {});
    }
  }, [activeSessionId, toggleIncognito]);

  return { isIncognito, toggle };
}
