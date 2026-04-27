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
import { Channel } from "@tauri-apps/api/core";
import { useSessionStore } from "../stores/session-store";
import { useMessageStore } from "../stores/message-store";
import type { SessionMetadata } from "../types/session";
import type { StudioEvent } from "../ipc/bindings";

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
  // resumeSession -- SESS-02 session resume with StoredMessage[] dispatch
  // ---------------------------------------------------------------------------
  // resume_session IPC returns Vec<StoredMessage> directly as the IPC result.
  // The Channel is still passed for the SessionResumed lifecycle event only.
  // This function dispatches each returned message into the message store
  // based on its role, reconstructing the conversation for the user.
  //
  // NOTE: handleEvent from use-event-stream.ts is NOT used here. Its batching
  // timer and streaming-oriented dispatch are inappropriate for historical
  // message reconstruction.
  const resumeSession = useCallback(async (sessionId: string) => {
    const { commands } = await import("../ipc/bindings");
    const msgStore = useMessageStore.getState();

    // 1. Clear current messages and set active session
    msgStore.clearMessages();
    useSessionStore.getState().setActiveSession(sessionId);

    // 2. Create a channel for the SessionResumed lifecycle event.
    // handleEvent's default case in use-event-stream.ts ignores
    // session_resumed -- that's intentional. The lifecycle signal is
    // informational; all message data comes from the direct return value.
    const channel = new Channel<StudioEvent>();
    channel.onmessage = () => {
      // SessionResumed lifecycle signal -- no action needed.
      // Could be used for future analytics or loading indicators.
    };

    // 3. Invoke resume_session IPC -- returns StoredMessage[] directly
    try {
      const result = await commands.resumeSession(sessionId, channel);

      // Race guard: if user clicked another session while we were awaiting,
      // discard these results. The newer click's response will be dispatched
      // instead. This prevents Session A's messages appearing under Session B.
      const currentActive = useSessionStore.getState().activeSessionId;
      if (currentActive !== sessionId) return;

      if (result.status === "ok") {
        const messages = result.data;
        // 4. Dispatch each message into the message store by role
        for (const msg of messages) {
          if (msg.role === "user") {
            // addUserMessage adds a user message with generated id.
            // We use the stored content directly.
            msgStore.addUserMessage(msg.content);
          } else if (msg.role === "assistant") {
            // Assistant messages need 3-step dispatch:
            // addAssistantMessage creates a placeholder with status "streaming",
            // appendChunk fills in the content, completeMessage finalises it.
            const model = msg.model ?? "mock";
            msgStore.addAssistantMessage(msg.id, model);
            msgStore.appendChunk(msg.id, msg.content);
            msgStore.completeMessage(msg.id);
          }
          // system messages: skip for now (no UI in Phase 4)
        }
      } else {
        if (mountedRef.current) {
          setError(`Failed to resume session: ${result.error}`);
        }
      }
    } catch {
      if (mountedRef.current) {
        setError("Failed to resume session");
      }
    }
  }, []);

  return { loading, error, refetch: fetchSessions, resumeSession };
}
