/**
 * GREEN gate tests for useStreamStore.
 *
 * Tests the buffer/flush pipeline and cross-store dispatch into message-store.
 */
import { describe, it, expect, beforeEach } from "vitest";
import { useStreamStore } from "../stream-store";
import { useMessageStore } from "../message-store";

describe("useStreamStore", () => {
  beforeEach(() => {
    useMessageStore.getState().clearMessages();
    // Reset stream store to idle
    useStreamStore.setState({ state: "idle", activeMessageId: null, buffer: "" });
  });

  it("initial state is idle with no activeMessageId and empty buffer", () => {
    const s = useStreamStore.getState();
    expect(s.state).toBe("idle");
    expect(s.activeMessageId).toBeNull();
    expect(s.buffer).toBe("");
  });

  it("startStreaming sets state=streaming, activeMessageId, clears buffer", () => {
    useStreamStore.getState().startStreaming("stream-001");
    const s = useStreamStore.getState();
    expect(s.state).toBe("streaming");
    expect(s.activeMessageId).toBe("stream-001");
    expect(s.buffer).toBe("");
  });

  it("bufferChunk accumulates text in buffer without dispatching yet", () => {
    // Add message first so we can check its content stays empty
    useMessageStore.getState().addAssistantMessage("stream-002", "model");
    useStreamStore.getState().startStreaming("stream-002");
    useStreamStore.getState().bufferChunk("Hello ");
    useStreamStore.getState().bufferChunk("world");
    const s = useStreamStore.getState();
    expect(s.buffer).toBe("Hello world");
    // Message content must still be empty (not flushed yet)
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.content).toBe("");
  });

  it("flush dispatches accumulated buffer into message store and resets buffer", () => {
    useMessageStore.getState().addAssistantMessage("stream-003", "model");
    useStreamStore.getState().startStreaming("stream-003");
    useStreamStore.getState().bufferChunk("part1 ");
    useStreamStore.getState().bufferChunk("part2");
    useStreamStore.getState().flush();
    // Buffer is cleared
    expect(useStreamStore.getState().buffer).toBe("");
    // Message store now has the content
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.content).toBe("part1 part2");
  });

  it("stopStreaming flushes remaining buffer, calls completeMessage, sets idle", () => {
    useMessageStore.getState().addAssistantMessage("stream-004", "model");
    useStreamStore.getState().startStreaming("stream-004");
    useStreamStore.getState().bufferChunk("final chunk");
    useStreamStore.getState().stopStreaming();
    const s = useStreamStore.getState();
    expect(s.state).toBe("idle");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.content).toBe("final chunk");
    expect(msg.status).toBe("complete");
  });

  it("interrupt flushes remaining buffer, calls interruptMessage, sets idle", () => {
    useMessageStore.getState().addAssistantMessage("stream-005", "model");
    useStreamStore.getState().startStreaming("stream-005");
    useStreamStore.getState().bufferChunk("interrupted text");
    useStreamStore.getState().interrupt();
    const s = useStreamStore.getState();
    expect(s.state).toBe("idle");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.content).toBe("interrupted text");
    expect(msg.status).toBe("interrupted");
  });
});
