/**
 * useEventStream — wires a Tauri Channel<StudioEvent> to Zustand stores
 * with 24ms token batching (CHAT-06 requirement).
 *
 * # Exports
 *
 * - `useEventStream()` — React hook returning { sendMessage, stopGeneration }
 * - `handleEvent(stopTimer)` — pure event-handler factory (exported for unit tests)
 * - `BATCH_INTERVAL_MS` — 24ms batch interval constant (exported for unit tests)
 *
 * # 24ms batching design
 *
 * Token chunks arrive at high frequency during fast model responses.
 * Calling React setState on every token causes per-character re-renders
 * that saturate the main thread. Instead:
 *
 * 1. `onmessage` handler calls `bufferChunk(text)` — O(1) string concat,
 *    no React state update.
 * 2. A `setInterval(flush, 24)` timer runs while streaming is active.
 *    At each tick, `flush()` dispatches all buffered text to the message
 *    store in a single mutation → one React re-render per 24ms (~40 fps).
 * 3. Timer is started in `sendMessage`, stopped in all terminal paths
 *    (assistant_message, error, IPC error, unmount).
 *
 * # Security
 *
 * T-03-11 (timer leak): cleanup function returned from useEffect stops
 * the interval on component unmount. Timer is also stopped explicitly
 * on each terminal stream event.
 *
 * T-03-09 (race / concurrent sessions): the backend enforces single-session
 * serialisation. The frontend also tracks the timer ref to avoid double-start.
 *
 * # Phase 09-08 additions
 *
 * Added `memory_recalled` and `memory_written` handlers (MEM-S03, MEM-S05):
 * - `memory_recalled`: populates the memory-store citation map for the active
 *   streaming message, enabling inline citation chips.
 * - `memory_written`: fires a toast-with-undo so every memory write is visible.
 *   The undo callback calls `commands.memoryDelete` and shows a confirmation.
 */
import { useEffect, useRef, useCallback } from "react";
import { toast } from "sonner";
import { Channel } from "@tauri-apps/api/core";
import type { StudioEvent } from "../ipc/bindings";
import { useStreamStore } from "../stores/stream-store";
import { useMessageStore } from "../stores/message-store";
import { useArtifactStore } from "../stores/artifact-store";
import { useMemoryStore } from "../stores/memory-store";
import { useAgentStore } from "../stores/agent-store";
import { showMemoryWriteToast } from "../lib/memory-toast";
import { dispatchSessionTitled } from "./use-session-list";
import type { ApprovalTier } from "../types/agent";

/** Token batching interval in milliseconds — ~40 fps (CHAT-06). */
export const BATCH_INTERVAL_MS = 24;

/**
 * Distill a wrapped backend error string down to something readable in a
 * toast. Backend errors arrive nested ("model provider error: ... HTTP 402:
 * {json…}") which is unhelpful as a one-liner. Strip outer wrappers, parse
 * the embedded JSON when present, and cap the result.
 */
function formatStreamErrorMessage(raw: string): { title: string; description: string } {
  const jsonStart = raw.indexOf("{");
  let parsedMessage: string | undefined;
  let parsedCode: number | string | undefined;
  if (jsonStart >= 0) {
    try {
      const parsed = JSON.parse(raw.slice(jsonStart)) as {
        error?: { message?: string; code?: number | string };
      };
      parsedMessage = parsed.error?.message;
      parsedCode = parsed.error?.code;
    } catch {
      // Fall through to regex unwrapping.
    }
  }

  const codeMatch = /code=(\d{3,}|\w+)/.exec(raw);
  const code = parsedCode ?? codeMatch?.[1];

  const inner = parsedMessage
    ?? raw
      .replace(/^model provider error:\s*/i, "")
      .replace(/all \d+ attempts exhausted:\s*/i, "")
      .replace(/^model provider error:\s*/i, "")
      .replace(/^provider=\S+\s+code=\S+\s+message=/i, "")
      .trim();

  const title = code !== undefined ? `Provider error · ${code}` : "Provider error";
  const description = inner.length > 600 ? `${inner.slice(0, 597)}…` : inner;
  return { title, description };
}

/**
 * Pure event-handler factory.
 *
 * Returns a `(event: StudioEvent) => void` function that dispatches
 * channel events into the Zustand stores. Exported so unit tests can
 * exercise batching behaviour without React.
 *
 * @param stopTimer - callback to stop the 24ms batch interval timer
 */
export function handleEvent(
  stopTimer: () => void,
): (event: StudioEvent) => void {
  return function onMessage(event: StudioEvent) {
    // SessionTitled — forward to subscriber registry (Approach B).
    // This file does NOT import session-store; dispatchSessionTitled
    // routes to the handler registered in use-session-list.ts.
    if (event.type === "session_titled") {
      dispatchSessionTitled(event.session_id, event.title);
      return;
    }

    switch (event.type) {
      case "token_chunk": {
        // Buffer the chunk — do NOT flush immediately.
        // The 24ms timer calls flush() to batch multiple chunks per tick.
        useStreamStore.getState().bufferChunk(event.text);
        break;
      }

      case "assistant_message": {
        // Full message assembled — stop streaming and timer.
        // stopStreaming() flushes any remaining buffered text before
        // marking the message complete.
        useStreamStore.getState().stopStreaming();
        stopTimer();
        // Agent turn complete — clear running state for kill switch visibility.
        useAgentStore.getState().setAgentRunning(false);

        // Sync sibling info to backend for persistence.
        void (async () => {
          const { commands } = await import("../ipc/bindings");
          const { useSessionStore } = await import("../stores/session-store");
          const sessionId = useSessionStore.getState().activeSessionId;
          if (!sessionId) return;

          const messages = useMessageStore.getState().messages;
          const updates: Array<[string, string[]]> = [];
          for (const msg of messages) {
            if (msg.role !== "system" && "siblingIds" in msg && msg.siblingIds && msg.siblingIds.length > 1) {
              updates.push([msg.id, msg.siblingIds]);
            }
          }
          if (updates.length > 0) {
            await commands.updateMessageSiblings(sessionId, updates).catch(() => {});
          }
        })();
        break;
      }

      case "phase_start": {
        // Phase 10: wire phase lifecycle to agent-store phase groups.
        useAgentStore.getState().startPhase(event.phase);
        useAgentStore.getState().setAgentRunning(true);
        // Phase 16: clear active skill at the start of each new plan phase
        // so the SkillChip disappears when a new turn begins.
        if (event.phase === "plan") {
          useAgentStore.getState().setActiveSkill(null);
        }
        break;
      }

      case "phase_complete": {
        // Phase 10: end the active phase group.
        const activePhaseId = useAgentStore.getState().activePhaseGroupId;
        if (activePhaseId) {
          useAgentStore.getState().endPhase(activePhaseId, event.success);
        }
        break;
      }

      case "error": {
        if (event.code === "cancelled") {
          // User-cancelled stream — interrupt() flushes remaining buffer
          // and marks the message as interrupted (status: "interrupted").
          useStreamStore.getState().interrupt();
        } else {
          // Backend error — mark message as error state and surface the
          // reason as a toast so the user does not have to dig into the
          // DevTools network panel to see why the request failed.
          const activeId = useStreamStore.getState().activeMessageId;
          if (activeId) {
            useMessageStore.getState().errorMessage(activeId, event.message);
          }
          useStreamStore.getState().stopStreaming();
          {
            const { title, description } = formatStreamErrorMessage(event.message);
            toast.error(title, { description, duration: 12000 });
          }
        }
        stopTimer();
        break;
      }

      case "rate_limited": {
        // Rate limit detected — set resilience state for UI banner.
        useStreamStore.getState().setRateLimit(event.retry_after_ms);
        break;
      }

      case "circuit_state": {
        // Circuit breaker state change — set resilience state for UI pill.
        const cbState = event.state === "open" ? "open"
          : event.state === "recovered" ? "recovered"
          : "exhausted";
        useStreamStore.getState().setCircuitBreaker(
          event.provider,
          cbState as "open" | "recovered" | "exhausted",
          event.fallback,
          event.probe_in_ms,
        );
        break;
      }

      case "artifact_created": {
        useArtifactStore.getState().handleArtifactCreated(event);
        break;
      }

      case "artifact_updated": {
        useArtifactStore.getState().handleArtifactUpdated(event);
        break;
      }

      case "cost_update": {
        // Phase 10 (AGT-12): accumulate cost in agent-store.
        useAgentStore.getState().updateCost({
          inputTokens: event.input_tokens,
          outputTokens: event.output_tokens,
          costUsd: event.cost_usd,
          steps: event.steps,
        });
        break;
      }

      case "memory_recalled": {
        // MEM-S03: Populate citation store for the currently streaming message.
        // CitationHitResponse fields are structurally identical to CitationHit —
        // map explicitly to avoid coupling to the bindings type in the store.
        const activeId = useStreamStore.getState().activeMessageId;
        if (activeId) {
          useMemoryStore.getState().setCitations(
            activeId,
            (event.hits ?? []).map((h) => ({
              source_title: h.source_title,
              snippet: h.snippet,
              hlc_timestamp: h.hlc_timestamp,
              relevance_score: h.relevance_score,
            })),
          );
        }
        break;
      }

      case "memory_written": {
        // MEM-S05: Fire toast-with-undo on every memory write so no write
        // is silent from the user's perspective.
        showMemoryWriteToast(
          event.summary,
          // Undo callback: delete the entry via IPC, remove from local store,
          // and show a confirmation toast.
          async () => {
            try {
              const { commands } = await import("../ipc/bindings");
              await commands.memoryDelete(event.entry_id);
              useMemoryStore.getState().removeEntry(event.entry_id);
              toast("Memory removed", { duration: 3000 });
            } catch {
              toast.error("Failed to undo memory write");
            }
          },
          // Manage callback: navigate to the Settings > Memory panel.
          () => {
            window.dispatchEvent(
              new CustomEvent("helios:open-settings", { detail: { tab: "memory" } }),
            );
          },
        );
        break;
      }

      case "tool_dispatch": {
        // Phase 10 (AGT-06, AGT-14): route tool dispatch to the active phase group.
        const phaseId = useAgentStore.getState().activePhaseGroupId;
        if (phaseId) {
          useAgentStore.getState().addToolCall(phaseId, {
            callId: event.call_id,
            toolName: event.tool_name,
            inputPreview: event.input_preview,
            status: "running",
          });
        }
        break;
      }

      case "tool_result": {
        // Phase 10 (AGT-16): update tool call status in the active phase group.
        const toolPhaseId = useAgentStore.getState().activePhaseGroupId;
        if (toolPhaseId) {
          useAgentStore.getState().updateToolCall(
            toolPhaseId,
            event.call_id,
            {
              status: event.success ? "done" : "error",
              summary: event.summary,
            },
          );
        }
        break;
      }

      case "subagent_spawned": {
        // Phase 10 (AGT-04): add subagent pill to agent-store.
        // hueIndex is assigned by the store's cycling counter, not from the event.
        useAgentStore.getState().addSubagent({
          id: event.subagent_id,
          name: event.name,
          promptPreview: event.prompt_preview,
        });
        break;
      }

      case "checkpoint_created": {
        // Phase 10 (AGT-07): create a per-turn checkpoint for rewind.
        useAgentStore.getState().createCheckpoint(
          event.turn_index,
          event.message_ids,
          event.artifact_version_ids,
        );
        break;
      }

      case "approval_request": {
        // Phase 10 (AGT-11): enqueue approval request with tier-based deadline.
        useAgentStore.getState().enqueueApproval({
          requestId: event.request_id,
          toolName: event.tool_name,
          tier: event.tier as ApprovalTier,
          description: event.description,
          createdAt: Date.now(),
        });
        break;
      }

      case "spend_cap_warning": {
        // Phase 10 (AGT-13): toast at 80%, error toast at 100%.
        if (event.percentage >= 100) {
          toast.error(
            "Spend cap reached. Switching to fallback model to continue.",
            { duration: Infinity },
          );
        } else if (event.percentage >= 80) {
          toast.warning(
            `Approaching spend cap (${event.percentage.toFixed(0)}%)`,
            { duration: 5000 },
          );
        }
        break;
      }

      case "skill_activated": {
        // Phase 16: a skill was activated for this turn — show SkillChip
        // on the last assistant bubble via agent-store.
        useAgentStore.getState().setActiveSkill(event.skill_name);
        break;
      }

      default: {
        // Other events (engine recalled, session_resumed, etc.) not consumed
        // by the chat pipeline.
        break;
      }
    }
  };
}

/**
 * Standalone regenerate function — callable from any component without hooks.
 *
 * Finds the parent user message, creates a new assistant sibling, and streams
 * the regenerated response into it.
 */
export async function triggerRegenerate(assistantMessageId: string): Promise<void> {
  const { commands } = await import("../ipc/bindings");
  const messageStore = useMessageStore.getState();
  const messages = messageStore.messages;

  // Find the assistant message index
  const assistantIdx = messages.findIndex((m) => m.id === assistantMessageId);
  if (assistantIdx === -1) {
    toast.error("Cannot regenerate", { description: "Message not found" });
    return;
  }

  const assistantMsg = messages[assistantIdx];
  if (assistantMsg === undefined || assistantMsg.role !== "assistant") {
    toast.error("Cannot regenerate", { description: "Not an assistant message" });
    return;
  }

  // Find the parent user message by walking backward
  let userContent = "";
  for (let i = assistantIdx - 1; i >= 0; i--) {
    const msg = messages[i];
    if (msg !== undefined && msg.role === "user") {
      userContent = msg.content;
      break;
    }
  }

  if (!userContent) {
    toast.error("Cannot regenerate", { description: "No parent user message found" });
    return;
  }

  // Create a new sibling branch (preserves history for branch navigation)
  const newMessageId = messageStore.regenerateMessage(assistantMessageId);
  if (!newMessageId) {
    toast.error("Cannot regenerate", { description: "Failed to create branch" });
    return;
  }

  // Auto-switch to the new branch so the user sees the regenerated response
  messageStore.switchBranch(assistantMessageId, newMessageId);

  // Begin streaming state in the stream store for the NEW message
  useStreamStore.getState().startStreaming(newMessageId);

  // Start a local batch timer for this regeneration
  const batchTimer = setInterval(() => {
    const { buffer, flush, state } = useStreamStore.getState();
    if (state === "streaming" && buffer.length > 0) {
      flush();
    }
  }, BATCH_INTERVAL_MS);

  const stopTimer = () => clearInterval(batchTimer);

  // Create IPC channel and wire the event handler
  const channel = new Channel<StudioEvent>();
  channel.onmessage = handleEvent(stopTimer);

  try {
    const sessionId = (await import("../stores/session-store")).useSessionStore.getState().activeSessionId;
    const { useModelStore } = await import("../stores/model-store");
    const effectiveModel = useModelStore.getState().getEffectiveModel();
    const modelId = effectiveModel?.id ?? null;
    const { useSettingsStore } = await import("../stores/settings-store");
    const customInstructions = useSettingsStore.getState().customInstructions || null;

    const result = await commands.sendMessage(userContent, sessionId, modelId, customInstructions, true, channel);
    if (result.status === "error") {
      useStreamStore.getState().interrupt();
      stopTimer();
      const { title, description } = formatStreamErrorMessage(String(result.error));
      toast.error(title, { description, duration: 12000 });
    }
  } catch (err) {
    useStreamStore.getState().interrupt();
    stopTimer();
    toast.error("Failed to regenerate", {
      description: err instanceof Error ? err.message : String(err),
      duration: 8000,
    });
  }
}

/**
 * React hook that manages the Tauri Channel lifecycle and 24ms batching.
 *
 * @returns `{ sendMessage, stopGeneration }`
 *
 * ## sendMessage(content)
 *
 * 1. Adds assistant message placeholder to the message store.
 * 2. Starts streaming state in the stream store.
 * 3. Starts the 24ms batch timer.
 * 4. Creates a `Channel<StudioEvent>` and invokes `send_message` on the backend.
 * 5. On IPC error, forces a local interrupt to recover the UI.
 *
 * ## stopGeneration()
 *
 * Calls `commands.stopSession()` on the backend which triggers
 * `CancellationToken::cancel()`. The backend emits `Error { code: "cancelled" }`
 * which the channel handler observes and calls `interrupt()` locally.
 * If the IPC call fails (e.g., no active session), forces interrupt locally.
 */
export function useEventStream() {
  const batchTimerRef = useRef<ReturnType<typeof setInterval> | null>(null);

  // Start the 24ms flush timer — idempotent (no-op if already running).
  const startBatchTimer = useCallback(() => {
    if (batchTimerRef.current !== null) return;
    batchTimerRef.current = setInterval(() => {
      const { buffer, flush, state } = useStreamStore.getState();
      if (state === "streaming" && buffer.length > 0) {
        flush();
      }
    }, BATCH_INTERVAL_MS);
  }, []);

  // Stop the 24ms flush timer and clear the ref.
  const stopBatchTimer = useCallback(() => {
    if (batchTimerRef.current !== null) {
      clearInterval(batchTimerRef.current);
      batchTimerRef.current = null;
    }
  }, []);

  // T-03-11: Clean up timer on unmount so no interval leaks.
  useEffect(() => {
    return () => stopBatchTimer();
  }, [stopBatchTimer]);

  /**
   * Send a user message and begin streaming the assistant response.
   */
  const sendMessage = useCallback(
    async (content: string) => {
      const { commands } = await import("../ipc/bindings");
      const messageId = crypto.randomUUID();

      // Resolve the effective model up-front so the optimistic placeholder
      // displays the real model name (or id) instead of a stale "mock-studio"
      // literal that lingered from early scaffolding.
      const { useModelStore } = await import("../stores/model-store");
      const effectiveModel = useModelStore.getState().getEffectiveModel();
      const modelId = effectiveModel?.id ?? null;
      const placeholderName = effectiveModel?.id ?? effectiveModel?.name ?? "";

      // Add streaming assistant message placeholder to the message store.
      useMessageStore.getState().addAssistantMessage(messageId, placeholderName);

      // Begin streaming state in the stream store.
      useStreamStore.getState().startStreaming(messageId);

      // Start the 24ms batch flush timer.
      startBatchTimer();

      // Create IPC channel and wire the event handler.
      const channel = new Channel<StudioEvent>();
      channel.onmessage = handleEvent(stopBatchTimer);

      try {
        const sessionId = (await import("../stores/session-store")).useSessionStore.getState().activeSessionId;
        const { useSettingsStore } = await import("../stores/settings-store");
        const customInstructions = useSettingsStore.getState().customInstructions || null;
        const result = await commands.sendMessage(content, sessionId, modelId, customInstructions, false, channel);
        if (result.status === "error") {
          // Backend returned an error synchronously — interrupt locally and
          // toast the reason. Without the toast the user sees a silent
          // "interrupted" bubble with no hint of what went wrong.
          useStreamStore.getState().interrupt();
          stopBatchTimer();
          {
            const { title, description } = formatStreamErrorMessage(String(result.error));
            toast.error(title, { description, duration: 12000 });
          }
        }
      } catch (err) {
        // IPC invocation threw (e.g., channel send failure, deserialization
        // error) — force interrupt so the UI recovers from the streaming state.
        useStreamStore.getState().interrupt();
        stopBatchTimer();
        toast.error("Failed to send message", {
          description: err instanceof Error ? err.message : String(err),
          duration: 8000,
        });
      }
    },
    [startBatchTimer, stopBatchTimer],
  );

  /**
   * Cancel the currently active session.
   *
   * Sends `stop_session` to the backend which calls `CancellationToken::cancel()`.
   * The backend emits `Error { code: "cancelled" }` on the channel, which
   * `handleEvent` converts to `interrupt()`. If the IPC call fails (no active
   * session), we force interrupt locally to ensure the UI exits streaming state.
   */
  const stopGeneration = useCallback(async () => {
    const { commands } = await import("../ipc/bindings");
    try {
      await commands.stopSession();
    } catch {
      // No active session or backend error — interrupt locally.
      useStreamStore.getState().interrupt();
      stopBatchTimer();
    }
  }, [stopBatchTimer]);

  return { sendMessage, stopGeneration };
}
