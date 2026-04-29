/**
 * useSessionList -- loads sessions from IPC, handles SessionTitled events,
 * and exposes a resumeSession function that dispatches StoredMessage[]
 * into the message store.
 *
 * # Session resume (SESS-02)
 *
 * `resumeSession(sessionId)` calls `commands.resumeSession()` which returns
 * `StoredMessage[]` directly as the IPC result. The Channel is still passed
 * for the `SessionResumed` lifecycle event only. This function dispatches
 * each returned message into the message store based on its role:
 * - User messages: `addUserMessage(content)`
 * - Assistant messages: 3-step sequence -- `addAssistantMessage` creates a
 *   streaming placeholder, `appendChunk` fills content, `completeMessage`
 *   sets status to "complete".
 *
 * # Safety
 *
 * - Uses `mountedRef` to prevent state updates after unmount (Rule 2).
 * - Checks `activeSessionId` before dispatching resumed messages to prevent
 *   race conditions when user clicks sessions rapidly (Rule 1).
 *
 * @module
 */
import { useEffect, useCallback, useState, useRef } from "react";
import { useSessionStore } from "../stores/session-store";
import { useMessageStore } from "../stores/message-store";
import type { SessionMetadata } from "../types/session";

// ---------------------------------------------------------------------------
// SessionTitled subscriber registry (Approach B — self-contained handler)
// ---------------------------------------------------------------------------
// The handler logic (the setTitle call) lives entirely in use-session-list.ts.
// use-event-stream.ts only imports dispatchSessionTitled — it does NOT import
// session-store directly. This keeps the coupling minimal.
type SessionTitledHandler = (sessionId: string, title: string) => void;
let _sessionTitledHandler: SessionTitledHandler | null = null;

/** Register handler for SessionTitled events. Called from useSessionList mount. */
export function subscribeSessionTitled(handler: SessionTitledHandler): () => void {
  _sessionTitledHandler = handler;
  return () => {
    _sessionTitledHandler = null;
  };
}

/** Dispatch a SessionTitled event to the registered handler. Exported for use-event-stream. */
export function dispatchSessionTitled(sessionId: string, title: string): void {
  _sessionTitledHandler?.(sessionId, title);
}

const MSG_CACHE_PREFIX = "helios:msg-cache:";

export function saveMessageCache(sessionId: string): void {
  const { messages, activeBranches } = useMessageStore.getState();
  if (messages.length === 0) return;
  try {
    localStorage.setItem(
      `${MSG_CACHE_PREFIX}${sessionId}`,
      JSON.stringify({ messages, activeBranches }),
    );
  } catch {
    // QuotaExceeded or unavailable — degrade silently
  }
}

export function loadMessageCache(sessionId: string): boolean {
  const raw = localStorage.getItem(`${MSG_CACHE_PREFIX}${sessionId}`);
  if (!raw) return false;
  try {
    const { messages, activeBranches } = JSON.parse(raw) as {
      messages: unknown[];
      activeBranches: Record<string, string>;
    };
    if (!Array.isArray(messages) || messages.length === 0) return false;
    useMessageStore.setState({ messages: messages as ReturnType<typeof useMessageStore.getState>["messages"], activeBranches: activeBranches ?? {} });
    return true;
  } catch {
    localStorage.removeItem(`${MSG_CACHE_PREFIX}${sessionId}`);
    return false;
  }
}

export function removeMessageCache(sessionId: string): void {
  localStorage.removeItem(`${MSG_CACHE_PREFIX}${sessionId}`);
}

export function useSessionList() {
  const loadSessions = useSessionStore((s) => s.loadSessions);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Unmount safety: prevent state updates after component teardown (Rule 2).
  // StrictMode mounts → unmounts → remounts in dev; resetting `mountedRef` to
  // `true` at the start of the effect ensures the second mount is not
  // permanently flagged as unmounted (which would block setLoading(false) and
  // strand the sidebar in its skeleton-loading state).
  const mountedRef = useRef(true);
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
    };
  }, []);

  // ---------------------------------------------------------------------------
  // fetchSessions -- load session list from backend via IPC
  // ---------------------------------------------------------------------------
  const fetchSessions = useCallback(async () => {
    const { commands } = await import("../ipc/bindings");
    try {
      // Safety timeout: if the IPC bridge is unavailable (e.g. Studio loaded
      // outside the Tauri webview, or backend hung), `listSessions` may never
      // resolve. Race against a 5s deadline so the UI degrades to the empty
      // state instead of showing skeleton loaders forever.
      const result = await Promise.race([
        commands.listSessions(),
        new Promise<{ status: "error"; error: string }>((resolve) =>
          setTimeout(() => resolve({ status: "error", error: "IPC unavailable (timed out)" }), 5000),
        ),
      ]);
      if (!mountedRef.current) return;

      if (result.status === "ok") {
        // Map backend SessionMetaResponse (snake_case) to frontend SessionMetadata (camelCase)
        const sessions: SessionMetadata[] = result.data.map((s) => ({
          id: s.id,
          title: s.title,
          pinned: s.pinned,
          createdAt: s.created_at,
          updatedAt: s.updated_at,
          projectId: s.project_id,
          parentSessionId: s.parent_session_id,
        }));
        loadSessions(sessions);
      } else {
        setError(result.error);
      }
    } catch {
      if (mountedRef.current) {
        setError("Failed to load sessions");
      }
    } finally {
      if (mountedRef.current) {
        setLoading(false);
      }
    }
  }, [loadSessions]);

  // Load sessions on mount
  useEffect(() => {
    void fetchSessions();
  }, [fetchSessions]);

  // ---------------------------------------------------------------------------
  // SessionTitled subscriber — registers handler for real-time title updates
  // ---------------------------------------------------------------------------
  useEffect(() => {
    const unsubscribe = subscribeSessionTitled((sessionId, title) => {
      useSessionStore.getState().setTitle(sessionId, title);
    });
    return unsubscribe;
  }, []);

  // ---------------------------------------------------------------------------
  // resumeSession -- delegates to setActiveSession; the centralized
  // useActiveSessionSync subscription handles save/clear/load.
  // ---------------------------------------------------------------------------
  const resumeSession = useCallback((sessionId: string) => {
    useSessionStore.getState().setActiveSession(sessionId);
  }, []);

  return { loading, error, refetch: fetchSessions, resumeSession };
}
