/**
 * Zustand store for streaming state and 24ms token batching.
 *
 * Exposes accumulator primitives (bufferChunk / flush) that the streaming
 * consumer drives at ~40fps via setInterval(flush, 24). The timer lives in
 * the consumer hook (Wave 2) — this store is timer-free.
 *
 * Cross-store communication: dispatches into useMessageStore via getState()
 * (vanilla JS access, safe outside React component tree).
 */
import { create } from "zustand";
import type { StreamingState } from "../types/chat";
import { useMessageStore } from "./message-store";

/** Rate limit state for UI display. */
export interface RateLimitState {
  /** Whether a rate limit is currently active. */
  active: boolean;
  /** Milliseconds until retry. */
  retryAfterMs: number;
}

/** Circuit breaker state for UI display. */
export interface CircuitBreakerState {
  /** Whether circuit breaker info is currently active. */
  active: boolean;
  /** Provider name whose circuit changed state. */
  provider: string;
  /** Current state: "open" | "recovered" | "exhausted". */
  state: "open" | "recovered" | "exhausted";
  /** Fallback provider name (if any). */
  fallback: string | null;
  /** Milliseconds until probe (when open). */
  probeInMs: number | null;
}

interface StreamState {
  /** Current streaming pipeline status. */
  state: StreamingState;
  /** Id of the assistant message currently being streamed into. */
  activeMessageId: string | null;
  /**
   * Internal text accumulator. Chunks are appended here by bufferChunk()
   * and dispatched to the message store in bulk by flush().
   */
  buffer: string;
  /** Current rate limit state (if any). */
  rateLimit: RateLimitState | null;
  /** Current circuit breaker state (if any). */
  circuitBreaker: CircuitBreakerState | null;

  /**
   * Begin streaming into a new assistant message.
   *
   * Resets buffer so a previous unfinished stream does not bleed through.
   */
  startStreaming(messageId: string): void;

  /**
   * Append a token chunk to the internal buffer without dispatching.
   *
   * The consumer calls this on every token_chunk IPC event, then calls
   * flush() on a ~24ms interval to batch multiple chunks into one
   * React state update (avoids per-token re-renders at high token rates).
   */
  bufferChunk(text: string): void;

  /**
   * Dispatch the accumulated buffer into the message store and reset.
   *
   * No-op when activeMessageId is null or buffer is empty.
   */
  flush(): void;

  /**
   * Signal that streaming finished normally.
   *
   * Flushes any remaining buffered text, marks the message complete, and
   * resets streaming state to idle.
   */
  stopStreaming(): void;

  /**
   * Signal that streaming was interrupted (user cancelled).
   *
   * Flushes any remaining buffered text, marks the message interrupted, and
   * resets streaming state to idle.
   */
  interrupt(): void;

  /** Set rate limit state from a backend RateLimited event. */
  setRateLimit(retryAfterMs: number): void;

  /** Clear rate limit state (retry succeeded or dismissed). */
  clearRateLimit(): void;

  /** Set circuit breaker state from a backend CircuitState event. */
  setCircuitBreaker(
    provider: string,
    state: "open" | "recovered" | "exhausted",
    fallback: string | null,
    probeInMs: number | null,
  ): void;

  /** Clear circuit breaker state. */
  clearCircuitBreaker(): void;
}

export const useStreamStore = create<StreamState>()((set, get) => ({
  state: "idle",
  activeMessageId: null,
  buffer: "",
  rateLimit: null,
  circuitBreaker: null,

  startStreaming(messageId) {
    set({ state: "streaming", activeMessageId: messageId, buffer: "" });
  },

  bufferChunk(text) {
    set((state) => ({ buffer: state.buffer + text }));
  },

  flush() {
    const { activeMessageId, buffer } = get();
    if (!activeMessageId || buffer === "") return;
    useMessageStore.getState().appendChunk(activeMessageId, buffer);
    set({ buffer: "" });
  },

  stopStreaming() {
    const { activeMessageId } = get();
    // Flush any remaining buffered text before marking complete
    get().flush();
    if (activeMessageId) {
      useMessageStore.getState().completeMessage(activeMessageId);
    }
    set({ state: "idle", activeMessageId: null, buffer: "", rateLimit: null, circuitBreaker: null });
  },

  interrupt() {
    const { activeMessageId } = get();
    // Flush any remaining buffered text before marking interrupted
    get().flush();
    if (activeMessageId) {
      useMessageStore.getState().interruptMessage(activeMessageId);
    }
    set({ state: "idle", activeMessageId: null, buffer: "", rateLimit: null, circuitBreaker: null });
  },

  setRateLimit(retryAfterMs) {
    set({ rateLimit: { active: true, retryAfterMs } });
  },

  clearRateLimit() {
    set({ rateLimit: null });
  },

  setCircuitBreaker(provider, state, fallback, probeInMs) {
    set({
      circuitBreaker: { active: true, provider, state, fallback, probeInMs },
    });
  },

  clearCircuitBreaker() {
    set({ circuitBreaker: null });
  },
}));
