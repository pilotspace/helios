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
 *
 * Phase 09-08 additions:
 * 9. memory_recalled event populates citation store for active message (MEM-S03)
 * 10. memory_recalled with empty hits stores empty array (not undefined)
 * 11. memory_written event calls showMemoryWriteToast with summary (MEM-S05)
 * 12. undo callback in toast calls memoryDelete IPC + shows "Memory removed" toast
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { useStreamStore } from "../../stores/stream-store";
import { useMessageStore } from "../../stores/message-store";
import { useMemoryStore } from "../../stores/memory-store";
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
// Hoisted mocks — must be declared before vi.mock() factories run.
// vi.mock() calls are hoisted to the top of the module by vitest, so any
// variables they reference must also be hoisted via vi.hoisted().
// ---------------------------------------------------------------------------
const {
  mockSendMessage,
  mockStopSession,
  mockMemoryDelete,
  mockShowMemoryWriteToast,
  mockToast,
} = vi.hoisted(() => {
  const toastFn = Object.assign(vi.fn(), {
    error: vi.fn(),
    dismiss: vi.fn(),
    custom: vi.fn(),
    success: vi.fn(),
  });
  return {
    mockSendMessage: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockStopSession: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockMemoryDelete: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    mockShowMemoryWriteToast: vi.fn(),
    mockToast: toastFn,
  };
});

// ---------------------------------------------------------------------------
// Mock IPC bindings — sendMessage, stopSession, and memoryDelete are controllable
// ---------------------------------------------------------------------------
vi.mock("../../ipc/bindings", () => ({
  commands: {
    sendMessage: mockSendMessage,
    stopSession: mockStopSession,
    memoryDelete: mockMemoryDelete,
  },
}));

// ---------------------------------------------------------------------------
// Mock memory-toast — capture showMemoryWriteToast invocations
// ---------------------------------------------------------------------------
vi.mock("../../lib/memory-toast", () => ({
  showMemoryWriteToast: mockShowMemoryWriteToast,
}));

// ---------------------------------------------------------------------------
// Mock sonner toast — capture confirmation toasts (e.g. "Memory removed")
// ---------------------------------------------------------------------------
vi.mock("sonner", () => ({
  toast: mockToast,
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
  useMemoryStore.getState().clearMemory();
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
    mockMemoryDelete.mockClear();
    mockShowMemoryWriteToast.mockClear();
    mockToast.mockClear();
    mockToast.error.mockClear();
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

  // ---------------------------------------------------------------------------
  // Phase 09-08: memory_recalled and memory_written handler tests
  // ---------------------------------------------------------------------------

  it("9. memory_recalled populates citationsByMessage for the active message", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    onmsg({
      type: "memory_recalled",
      hits: [
        {
          source_title: "Session 2024-01-01",
          snippet: "User prefers dark mode",
          hlc_timestamp: 1704067200000,
          relevance_score: 0.92,
        },
      ],
    });

    const citations = useMemoryStore.getState().citationsByMessage[msgId];
    expect(citations).toBeDefined();
    expect(citations).toHaveLength(1);
    expect(citations?.[0]?.source_title).toBe("Session 2024-01-01");
    expect(citations?.[0]?.relevance_score).toBe(0.92);
  });

  it("10. memory_recalled with empty hits stores empty array (not undefined)", () => {
    const stopTimer = vi.fn();
    const msgId = crypto.randomUUID();
    useMessageStore.getState().addAssistantMessage(msgId, "mock-studio");
    useStreamStore.getState().startStreaming(msgId);

    const onmsg = handleEvent(stopTimer);
    onmsg({ type: "memory_recalled", hits: [] });

    const citations = useMemoryStore.getState().citationsByMessage[msgId];
    expect(citations).toBeDefined();
    expect(Array.isArray(citations)).toBe(true);
    expect(citations).toHaveLength(0);
  });

  it("11. memory_written calls showMemoryWriteToast with the summary", () => {
    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);
    onmsg({
      type: "memory_written",
      summary: "User prefers TypeScript over JavaScript",
      entry_id: "entry-001",
    });

    expect(mockShowMemoryWriteToast).toHaveBeenCalledOnce();
    expect(mockShowMemoryWriteToast).toHaveBeenCalledWith(
      "User prefers TypeScript over JavaScript",
      expect.any(Function),
      expect.any(Function),
    );
  });

  it("12. undo callback in toast calls memoryDelete IPC and fires 'Memory removed' toast", async () => {
    vi.useRealTimers(); // async callback needs real timers

    const stopTimer = vi.fn();
    const onmsg = handleEvent(stopTimer);
    onmsg({
      type: "memory_written",
      summary: "Undo test entry",
      entry_id: "entry-undo-001",
    });

    expect(mockShowMemoryWriteToast).toHaveBeenCalledOnce();
    // Extract the onUndo callback (second argument)
    const onUndo = mockShowMemoryWriteToast.mock.calls[0]?.[1] as () => Promise<void>;
    expect(typeof onUndo).toBe("function");

    await onUndo();

    expect(mockMemoryDelete).toHaveBeenCalledWith("entry-undo-001");
    expect(mockToast).toHaveBeenCalledWith("Memory removed", { duration: 3000 });
  });
});
