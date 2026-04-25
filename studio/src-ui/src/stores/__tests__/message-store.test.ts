/**
 * RED gate tests for useMessageStore.
 *
 * All assertions here MUST fail before store implementation exists.
 * Tests exercise behavioral invariants that tsc --noEmit alone cannot verify.
 */
import { describe, it, expect, beforeEach } from "vitest";
import { useMessageStore } from "../message-store";

describe("useMessageStore", () => {
  beforeEach(() => {
    useMessageStore.getState().clearMessages();
  });

  it("addUserMessage returns a non-empty string id and appends a UserMessage", () => {
    const store = useMessageStore.getState();
    const id = store.addUserMessage("hello world");
    expect(typeof id).toBe("string");
    expect(id.length).toBeGreaterThan(0);
    const msgs = useMessageStore.getState().messages;
    expect(msgs).toHaveLength(1);
    const msg = msgs[0];
    expect(msg?.role).toBe("user");
    expect(msg?.content).toBe("hello world");
  });

  it("addUserMessage includes attachments and mentionChips when provided", () => {
    const store = useMessageStore.getState();
    const attach = [{ id: "a1", type: "file" as const, name: "notes.md", size: 100, mimeType: "text/markdown" }];
    const chips = [{ id: "c1", category: "files" as const, label: "notes.md", value: "/path/notes.md" }];
    store.addUserMessage("with context", attach, chips);
    const msg = useMessageStore.getState().messages[0];
    expect(msg?.role).toBe("user");
    if (msg?.role !== "user") throw new Error("not user");
    expect(msg.attachments).toHaveLength(1);
    expect(msg.mentionChips).toHaveLength(1);
  });

  it("addAssistantMessage appends AssistantMessage with status=streaming", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-001", "claude-opus-4-7");
    const msgs = useMessageStore.getState().messages;
    expect(msgs).toHaveLength(1);
    const msg = msgs[0];
    expect(msg?.role).toBe("assistant");
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.id).toBe("msg-001");
    expect(msg.model).toBe("claude-opus-4-7");
    expect(msg.status).toBe("streaming");
    expect(msg.content).toBe("");
  });

  it("appendChunk concatenates text to existing assistant message", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-002", "claude-haiku-4-5");
    store.appendChunk("msg-002", "Hello ");
    store.appendChunk("msg-002", "world");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.content).toBe("Hello world");
  });

  it("appendChunk is a no-op when messageId does not exist (T-03-01)", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-003", "claude-haiku-4-5");
    // Calling with a non-existent id must not throw or corrupt state
    store.appendChunk("NONEXISTENT", "ghost text");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.content).toBe("");
  });

  it("completeMessage sets status=complete", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-004", "model");
    store.completeMessage("msg-004");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.status).toBe("complete");
  });

  it("interruptMessage sets status=interrupted", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-005", "model");
    store.interruptMessage("msg-005");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.status).toBe("interrupted");
  });

  it("errorMessage sets status=error", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-006", "model");
    store.errorMessage("msg-006", "network timeout");
    const msg = useMessageStore.getState().messages[0];
    if (msg?.role !== "assistant") throw new Error("not assistant");
    expect(msg.status).toBe("error");
  });

  it("clearMessages resets to empty array", () => {
    const store = useMessageStore.getState();
    store.addUserMessage("one");
    store.addAssistantMessage("msg-007", "model");
    store.clearMessages();
    expect(useMessageStore.getState().messages).toHaveLength(0);
  });

  it("appendChunk creates new object reference so React can re-render", () => {
    const store = useMessageStore.getState();
    store.addAssistantMessage("msg-008", "model");
    const before = useMessageStore.getState().messages[0];
    store.appendChunk("msg-008", "chunk");
    const after = useMessageStore.getState().messages[0];
    // Must be a new object reference, not mutated in-place
    expect(after).not.toBe(before);
  });
});
