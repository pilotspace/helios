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

  // =========================================================================
  // Branch operations (Phase 4 — Plan 04-02)
  // =========================================================================
  describe("branch operations", () => {
    // -----------------------------------------------------------------------
    // Branch field initialization (3 tests)
    // -----------------------------------------------------------------------
    describe("branch field initialization", () => {
      it("addUserMessage returns message with siblingIds containing its own id", () => {
        const store = useMessageStore.getState();
        const id = store.addUserMessage("hello");
        const msg = useMessageStore.getState().messages[0];
        expect(msg?.role).toBe("user");
        if (msg?.role !== "user") throw new Error("not user");
        expect(msg.siblingIds).toEqual([id]);
      });

      it("addAssistantMessage returns message with siblingIds containing its own id", () => {
        const store = useMessageStore.getState();
        store.addAssistantMessage("ast-001", "claude-opus-4-7");
        const msg = useMessageStore.getState().messages[0];
        expect(msg?.role).toBe("assistant");
        if (msg?.role !== "assistant") throw new Error("not assistant");
        expect(msg.siblingIds).toEqual(["ast-001"]);
      });

      it("existing store operations (appendChunk, completeMessage) still work on messages with siblingIds", () => {
        const store = useMessageStore.getState();
        store.addAssistantMessage("ast-002", "model");
        // siblingIds should be set
        const before = useMessageStore.getState().messages[0];
        if (before?.role !== "assistant") throw new Error("not assistant");
        expect(before.siblingIds).toEqual(["ast-002"]);
        // appendChunk should still work
        store.appendChunk("ast-002", "hello ");
        store.appendChunk("ast-002", "world");
        store.completeMessage("ast-002");
        const after = useMessageStore.getState().messages[0];
        if (after?.role !== "assistant") throw new Error("not assistant");
        expect(after.content).toBe("hello world");
        expect(after.status).toBe("complete");
        // siblingIds should be preserved after mutations
        expect(after.siblingIds).toEqual(["ast-002"]);
      });
    });

    // -----------------------------------------------------------------------
    // editMessage (5 tests)
    // -----------------------------------------------------------------------
    describe("editMessage", () => {
      it("creates new sibling UserMessage with updated content", () => {
        const store = useMessageStore.getState();
        const origId = store.addUserMessage("original text");
        store.addAssistantMessage("ast-010", "model");
        store.completeMessage("ast-010");

        const newId = store.editMessage(origId, "edited text");
        expect(newId).not.toBe("");
        expect(newId).not.toBe(origId);

        const msgs = useMessageStore.getState().messages;
        const newMsg = msgs.find((m) => m.id === newId);
        expect(newMsg).toBeDefined();
        expect(newMsg?.role).toBe("user");
        if (newMsg?.role !== "user") throw new Error("not user");
        expect(newMsg.content).toBe("edited text");
      });

      it("updates siblingIds on both original and new message", () => {
        const store = useMessageStore.getState();
        const origId = store.addUserMessage("original");
        const newId = store.editMessage(origId, "edited");
        expect(newId).not.toBe("");

        const msgs = useMessageStore.getState().messages;
        const origMsg = msgs.find((m) => m.id === origId);
        const newMsg = msgs.find((m) => m.id === newId);

        if (origMsg?.role !== "user") throw new Error("orig not user");
        if (newMsg?.role !== "user") throw new Error("new not user");
        expect(origMsg.siblingIds).toContain(origId);
        expect(origMsg.siblingIds).toContain(newId);
        expect(newMsg.siblingIds).toContain(origId);
        expect(newMsg.siblingIds).toContain(newId);
      });

      it("removes messages after the edit point", () => {
        const store = useMessageStore.getState();
        const userMsgId = store.addUserMessage("question");
        store.addAssistantMessage("ast-020", "model");
        store.completeMessage("ast-020");

        // Before edit: [user, assistant]
        expect(useMessageStore.getState().messages).toHaveLength(2);

        store.editMessage(userMsgId, "new question");

        // After edit: messages after original should be removed, new message appended
        // Original user msg preserved (in messages array), assistant removed, new user msg added
        const msgs = useMessageStore.getState().messages;
        // Should have: original user + new user sibling (assistant removed)
        const assistantMsgs = msgs.filter((m) => m.id === "ast-020");
        expect(assistantMsgs).toHaveLength(0);
      });

      it("returns new message id", () => {
        const store = useMessageStore.getState();
        const origId = store.addUserMessage("hello");
        const newId = store.editMessage(origId, "hi");
        expect(typeof newId).toBe("string");
        expect(newId.length).toBeGreaterThan(0);
        expect(newId).not.toBe(origId);
      });

      it("returns empty string on non-existent id", () => {
        const store = useMessageStore.getState();
        const result = store.editMessage("NONEXISTENT", "text");
        expect(result).toBe("");
      });
    });

    // -----------------------------------------------------------------------
    // regenerateMessage (4 tests)
    // -----------------------------------------------------------------------
    describe("regenerateMessage", () => {
      it("creates new sibling AssistantMessage with streaming status", () => {
        const store = useMessageStore.getState();
        store.addUserMessage("question");
        store.addAssistantMessage("ast-030", "model");
        store.completeMessage("ast-030");

        const newId = store.regenerateMessage("ast-030");
        expect(newId).not.toBe("");

        const msgs = useMessageStore.getState().messages;
        const newMsg = msgs.find((m) => m.id === newId);
        expect(newMsg).toBeDefined();
        expect(newMsg?.role).toBe("assistant");
        if (newMsg?.role !== "assistant") throw new Error("not assistant");
        expect(newMsg.status).toBe("streaming");
        expect(newMsg.content).toBe("");
        expect(newMsg.model).toBe("model");
      });

      it("updates siblingIds on both original and new", () => {
        const store = useMessageStore.getState();
        store.addUserMessage("q");
        store.addAssistantMessage("ast-031", "model");
        store.completeMessage("ast-031");

        const newId = store.regenerateMessage("ast-031");
        expect(newId).not.toBe("");

        const msgs = useMessageStore.getState().messages;
        const origMsg = msgs.find((m) => m.id === "ast-031");
        const newMsg = msgs.find((m) => m.id === newId);

        if (origMsg?.role !== "assistant") throw new Error("orig not assistant");
        if (newMsg?.role !== "assistant") throw new Error("new not assistant");
        expect(origMsg.siblingIds).toContain("ast-031");
        expect(origMsg.siblingIds).toContain(newId);
        expect(newMsg.siblingIds).toContain("ast-031");
        expect(newMsg.siblingIds).toContain(newId);
      });

      it("returns new message id", () => {
        const store = useMessageStore.getState();
        store.addUserMessage("q");
        store.addAssistantMessage("ast-032", "model");
        store.completeMessage("ast-032");

        const newId = store.regenerateMessage("ast-032");
        expect(typeof newId).toBe("string");
        expect(newId.length).toBeGreaterThan(0);
        expect(newId).not.toBe("ast-032");
      });

      it("returns empty string on non-assistant message", () => {
        const store = useMessageStore.getState();
        const userId = store.addUserMessage("user msg");
        const result = store.regenerateMessage(userId);
        expect(result).toBe("");
      });
    });

    // -----------------------------------------------------------------------
    // switchBranch (3 tests)
    // -----------------------------------------------------------------------
    describe("switchBranch", () => {
      it("updates activeBranches to map branch point to target sibling", () => {
        const store = useMessageStore.getState();
        const origId = store.addUserMessage("original");
        const newId = store.editMessage(origId, "edited");
        expect(newId).not.toBe("");

        // Switch to the new sibling
        store.switchBranch(origId, newId);

        const state = useMessageStore.getState();
        // activeBranches should map the branch point key to the target sibling
        expect(state.activeBranches[origId]).toBe(newId);
      });

      it("is a no-op when targetSiblingId is not in siblingIds", () => {
        const store = useMessageStore.getState();
        const origId = store.addUserMessage("msg");
        const stateBefore = useMessageStore.getState();

        store.switchBranch(origId, "INVALID_SIBLING");

        const stateAfter = useMessageStore.getState();
        // activeBranches should not have changed
        expect(stateAfter.activeBranches).toEqual(stateBefore.activeBranches);
      });

      it("getBranchInfo returns correct current/total/siblingIds", () => {
        const store = useMessageStore.getState();
        const id1 = store.addUserMessage("first version");
        const id2 = store.editMessage(id1, "second version");
        expect(id2).not.toBe("");

        const info = store.getBranchInfo(id1);
        expect(info.current).toBe(1);
        expect(info.total).toBe(2);
        expect(info.siblingIds).toContain(id1);
        expect(info.siblingIds).toContain(id2);

        const info2 = store.getBranchInfo(id2);
        expect(info2.current).toBe(2);
        expect(info2.total).toBe(2);
        expect(info2.siblingIds).toContain(id1);
        expect(info2.siblingIds).toContain(id2);
      });
    });

    // -----------------------------------------------------------------------
    // Backward compatibility (2 tests)
    // -----------------------------------------------------------------------
    describe("backward compatibility", () => {
      it("all existing message-store tests still pass (covered by the outer describe block)", () => {
        // This is a meta-test: the fact that the outer describe block tests pass
        // validates backward compatibility. We verify construction without siblingIds works.
        const store = useMessageStore.getState();
        const id = store.addUserMessage("compat check");
        const msgs = useMessageStore.getState().messages;
        expect(msgs).toHaveLength(1);
        expect(msgs[0]?.role).toBe("user");
        expect(msgs[0]?.content).toBe("compat check");
        // ID is still returned correctly
        expect(msgs[0]?.id).toBe(id);
      });

      it("messages without siblingIds (Phase 3 shape) work with getBranchInfo", () => {
        // Inject a Phase 3 legacy message WITHOUT siblingIds using setState
        useMessageStore.setState({
          messages: [
            {
              id: "legacy-msg-001",
              role: "user" as const,
              content: "legacy message",
              attachments: [],
              mentionChips: [],
              createdAt: Date.now(),
              // NOTE: no siblingIds, no parentId — Phase 3 shape
            },
          ],
        });

        const store = useMessageStore.getState();
        const info = store.getBranchInfo("legacy-msg-001");
        // Should fall back to [message.id] when siblingIds is undefined
        expect(info.current).toBe(1);
        expect(info.total).toBe(1);
        expect(info.siblingIds).toEqual(["legacy-msg-001"]);
      });
    });
  });
});
