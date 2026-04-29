import { useEffect } from "react";
import { useSessionStore } from "../stores/session-store";
import { useMessageStore } from "../stores/message-store";
import { useAgentStore } from "../stores/agent-store";
import { useArtifactStore } from "../stores/artifact-store";
import { useMemoryStore } from "../stores/memory-store";
import { useStreamStore } from "../stores/stream-store";
import { saveMessageCache, loadMessageCache } from "./use-session-list";

async function loadFromBackend(sessionId: string): Promise<void> {
  const { commands } = await import("../ipc/bindings");
  const { Channel } = await import("@tauri-apps/api/core");
  const channel = new Channel();
  channel.onmessage = () => {};

  try {
    const result = await commands.resumeSession(sessionId, channel);
    if (useSessionStore.getState().activeSessionId !== sessionId) return;
    if (result.status === "ok") {
      useMessageStore.getState().loadMessages(result.data);
    }
  } catch {
    // Degrade silently — user sees empty chat
  }
}

export function useActiveSessionSync(): void {
  useEffect(() => {
    let debounceTimer: ReturnType<typeof setTimeout> | null = null;

    const unsubSession = useSessionStore.subscribe((state, prevState) => {
      const newId = state.activeSessionId;
      const prevId = prevState.activeSessionId;
      if (newId === prevId) return;

      if (prevId) saveMessageCache(prevId);

      useMessageStore.getState().clearMessages();
      useAgentStore.getState().clearSubagents();
      useArtifactStore.getState().reset();
      useMemoryStore.getState().clearMemory();

      if (!newId) return;

      if (loadMessageCache(newId)) return;

      void loadFromBackend(newId);
    });

    const unsubMessages = useMessageStore.subscribe((state, prevState) => {
      if (
        state.messages === prevState.messages &&
        state.activeBranches === prevState.activeBranches
      ) {
        return;
      }
      if (debounceTimer) clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => {
        const sessionId = useSessionStore.getState().activeSessionId;
        if (!sessionId) return;
        if (useStreamStore.getState().state === "streaming") return;
        saveMessageCache(sessionId);
      }, 300);
    });

    return () => {
      unsubSession();
      unsubMessages();
      if (debounceTimer) clearTimeout(debounceTimer);
    };
  }, []);
}
