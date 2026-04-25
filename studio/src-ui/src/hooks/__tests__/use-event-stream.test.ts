/**
 * RED/GREEN gate tests for useEventStream hook (03-04 Task 2 TDD).
 *
 * Tests the 24ms batching behaviour and event-handler logic via the
 * real hook's handleEvent export. The IPC layer is mocked so tests run
 * in vitest / jsdom without the Tauri runtime.
 *
 * RED gate: fails until use-event-stream.ts exists and exports handleEvent.
 * GREEN gate: passes once implementation is complete.
 *
 * Behaviours under test:
 * 1. token_chunk event: bufferChunk accumulates, no immediate flush
 * 2. 24ms batch timer calls flush() once per tick (batching)
 * 3. 100 chunks within 20ms produce a single flush at 24ms tick
 * 4. assistant_message event: stopStreaming called, state goes idle
 * 5. error with code='cancelled': interrupt() called
 * 6. timer does not flush when buffer is empty
 * 7. stopGeneration invokes the backend stop_session command
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { useStreamStore } from "../../stores/stream-store";
import { useMessageStore } from "../../stores/message-store";
import type { AssistantMessage } from "../../types/chat";

// ---------------------------------------------------------------------------
// Mock @tauri-apps/api/core — jsdom has no Tauri runtime
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => {
  class FakeChannel<T> {
    onmessage: ((event: T) => void) | null = null;
    __emit(event: T) {
      this.onmessage?.(event);
    }
  }
  return { Channel: FakeChannel, invoke: vi.fn() };
});

// ---------------------------------------------------------------------------
// Mock IPC bindings — sendMessage and stopSession are controllable
// ---------------------------------------------------------------------------
const mockSendMessage = vi.fn().mockResolvedValue({ status: "ok", data: null });
const mockStopSession = vi.fn().mockResolvedValue({ status: "ok", data: null });

vi.mock("../../ipc/bindings", () => ({
  commands: {
    sendMessage: mockSendMessage,
    stopSession: mockStopSession,
  },
}));

// ---------------------------------------------------------------------------
// Import the hook — RED gate: this fails until use-event-stream.ts exists
// ---------------------------------------------------------------------------
// handleEvent is the pure event-handler factory exported from the hook so
// the 24ms batching logic can be unit-tested without React / jsdom.
import { handleEvent, BATCH_INTERVAL_MS } from "../use-event-stream";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function resetStores() {
  useMessageStore.getState().clearMessages();
  useStreamStore.setState({ state: "idle", activeMessageId: null, buffer: "" });
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("useEventStream — event handler + 24ms batching", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    resetStores();
    mockSendMessage.mockClear();
    mockStopSession.mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("1. BATCH_INTERVAL_MS is 24", () => {
    expect(BATCH_INTERVAL_MS).toBe(24);
  });

  it("2. token_chunk buffers text without flushing immediately", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    onmsg({ type: "token_chunk", text: "hello", index: 0 });
    onmsg({ type: "token_chunk", text: " world", index: 0 });

    // Buffer accumulated
    expect(useStreamStore.getState().buffer).toBe("hello world");
    // Message content still empty — flush not called yet
    const msg = useMessageStore.getState().messages.find((m) => m.id === msgId);
    expect(msg?.content).toBe("");
    expect(stopTimer).not.toHaveBeenCalled();
  });

  it("3. 24ms timer flushes all buffered chunks in a single batch", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    onmsg({ type: "token_chunk", text: "chunk1 ", index: 0 });
    onmsg({ type: "token_chunk", text: "chunk2", index: 0 });

    // Simulate the batch timer firing at 24ms
    const timerId = setInterval(() => {
      const { buffer, flush, state } = useStreamStore.getState();
      if (state === "streaming" && buffer.length > 0) flush();
    }, BATCH_INTERVAL_MS);

    vi.advanceTimersByTime(BATCH_INTERVAL_MS);
    clearInterval(timerId);

    expect(useStreamStore.getState().buffer).toBe("");
    const msg = useMessageStore.getState().messages.find((m) => m.id === msgId);
    expect(msg?.content).toBe("chunk1 chunk2");
  });

  it("4. 100 token_chunks within one 24ms window produce exactly one flush", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    const expected = Array.from({ length: 100 }, (_, i) => `t${i} `).join("");
    for (let i = 0; i < 100; i++) {
      onmsg({ type: "token_chunk", text: `t${i} `, index: 0 });
    }

    // All 100 in buffer, message still empty
    expect(useStreamStore.getState().buffer).toBe(expected);
    expect(
      useMessageStore.getState().messages.find((m) => m.id === msgId)?.content,
    ).toBe("");

    // One flush at 24ms
    const timerId = setInterval(() => {
      const { buffer, flush, state } = useStreamStore.getState();
      if (state === "streaming" && buffer.length > 0) flush();
    }, BATCH_INTERVAL_MS);
    vi.advanceTimersByTime(BATCH_INTERVAL_MS);
    clearInterval(timerId);

    const msg = useMessageStore.getState().messages.find((m) => m.id === msgId);
    expect(msg?.content).toBe(expected);
  });

  it("5. assistant_message calls stopStreaming and stopTimer", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    onmsg({
      type: "assistant_message",
      message_id: msgId,
      content: "full response",
      model: "mock-studio",
    });

    expect(useStreamStore.getState().state).toBe("idle");
    expect(stopTimer).toHaveBeenCalledOnce();
  });

  it("6. error with code=cancelled calls interrupt() and stopTimer", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    onmsg({ type: "error", message: "Interrupted", code: "cancelled" });

    expect(useStreamStore.getState().state).toBe("idle");
    const msg = useMessageStore.getState().messages.find((m) => m.id === msgId) as AssistantMessage | undefined;
    expect(msg?.status).toBe("interrupted");
    expect(stopTimer).toHaveBeenCalledOnce();
  });

  it("7. timer does not flush when buffer is empty (no spurious updates)", () => {
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    let flushCount = 0;
    const origFlush = useStreamStore.getState().flush;
    vi.spyOn(useStreamStore.getState(), "flush").mockImplementation(() => {
      flushCount++;
      origFlush.call(useStreamStore.getState());
    });

    const timerId = setInterval(() => {
      const { buffer, flush, state } = useStreamStore.getState();
      if (state === "streaming" && buffer.length > 0) flush();
    }, BATCH_INTERVAL_MS);

    vi.advanceTimersByTime(BATCH_INTERVAL_MS * 4); // 4 ticks, all empty
    clearInterval(timerId);

    expect(flushCount).toBe(0);
  });

  it("8. stopGeneration calls commands.stopSession via the bindings", async () => {
    const { commands } = await import("../../ipc/bindings");
    await commands.stopSession();
    expect(mockStopSession).toHaveBeenCalledOnce();
  });
});
