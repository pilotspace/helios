/**
 * Zustand store for conversation messages.
 *
 * Manages the ordered list of UserMessage, AssistantMessage, and SystemMessage
 * objects. All mutations produce new object references (no in-place mutation)
 * so React re-renders correctly on state changes.
 *
 * Phase 4 additions: branch model with parentId/siblingIds for
 * edit-to-branch (CHAT-08) and regenerate-as-sibling (CHAT-10).
 *
 * Cross-store access: useStreamStore reads this store via getState().
 */
import { create } from "zustand";
import type { Message, UserMessage, AssistantMessage, Attachment, MentionChip } from "../types/chat";

interface MessageState {
  /** Ordered list of conversation messages. */
  messages: Message[];

  /** Tracks which sibling is active at each branch point. Key = first sibling id, value = active sibling id. */
  activeBranches: Record<string, string>;

  /**
   * Append a new user message and return its generated id.
   *
   * @param content  The text content.
   * @param attachments  Optional file/image attachments.
   * @param chips  Optional @mention chips.
   * @returns The UUID assigned to this message.
   */
  addUserMessage(content: string, attachments?: Attachment[], chips?: MentionChip[]): string;

  /**
   * Append a new assistant message with status='streaming'.
   *
   * @param messageId  The message id sourced from the backend provider.
   * @param model  Model identifier string (e.g. "claude-opus-4-7").
   */
  addAssistantMessage(messageId: string, model: string): void;

  /**
   * Concatenate text to an existing assistant message's content.
   *
   * No-op when messageId is not found (T-03-01 mitigation — validates id
   * before mutation to prevent tampering via fabricated stream events).
   *
   * Creates a new message object reference so React detects the change.
   *
   * @param messageId  Id of the assistant message to update.
   * @param text  Text chunk to append.
   */
  appendChunk(messageId: string, text: string): void;

  /** Mark an assistant message as complete (streaming finished normally). */
  completeMessage(messageId: string): void;

  /** Mark an assistant message as interrupted (user cancelled). */
  interruptMessage(messageId: string): void;

  /** Mark an assistant message as error (backend reported failure). */
  errorMessage(messageId: string, error: string): void;

  /** Remove all messages and reset to an empty conversation. */
  clearMessages(): void;

  /**
   * Load messages from backend storage with branch structure preserved.
   * Used when resuming a session to restore the full conversation tree.
   *
   * @param messages  Array of stored messages with optional sibling/parent IDs.
   */
  loadMessages(messages: Array<{
    id: string;
    role: string;
    content: string;
    model?: string | null;
    created_at: number;
    parent_id?: string | null;
    sibling_ids?: string[] | null;
  }>): void;

  /**
   * Create a new sibling UserMessage by editing an existing message.
   * Non-destructive: original message is preserved with updated siblingIds.
   * Messages after the edit point are removed from the active branch.
   *
   * @param messageId  Id of the message to edit.
   * @param newContent  New text content for the sibling message.
   * @returns The id of the new sibling message, or "" if messageId not found.
   */
  editMessage(messageId: string, newContent: string): string;

  /**
   * Create a new sibling AssistantMessage with status="streaming".
   * Non-destructive: original message is preserved with updated siblingIds.
   *
   * @param messageId  Id of the assistant message to regenerate.
   * @returns The id of the new sibling message, or "" if invalid.
   */
  regenerateMessage(messageId: string): string;

  /**
   * Switch the active branch at a given message position.
   * Updates activeBranches mapping. No-op if targetSiblingId is not in siblingIds.
   *
   * @param messageId  Id of the current message at the branch point.
   * @param targetSiblingId  Id of the sibling to switch to.
   */
  switchBranch(messageId: string, targetSiblingId: string): void;

  /**
   * Get branch navigation info for a message.
   * Uses defensive fallback: message.siblingIds ?? [message.id].
   *
   * @param messageId  Id of the message to query.
   * @returns Branch info with 1-based current index, total count, and siblingIds.
   */
  getBranchInfo(messageId: string): { current: number; total: number; siblingIds: string[] };

  /**
   * Retain only messages whose IDs are in keepMessageIds.
   * Used by the rewind system (AGT-08) to truncate the conversation to
   * a checkpoint snapshot. Passing an empty array clears all messages.
   *
   * @param keepMessageIds  Array of message IDs to keep; all others are removed.
   */
  truncateAfter(keepMessageIds: string[]): void;
}

/** Helper: safely read siblingIds from any Message, falling back to [message.id] for SystemMessage or Phase 3 messages. */
function getSiblingIds(msg: Message): string[] {
  if (msg.role === "system") return [msg.id];
  return msg.siblingIds ?? [msg.id];
}

/** Helper: update an assistant message at a known index. Returns new messages array or null if not applicable. */
function updateAssistantAt(
  messages: Message[],
  idx: number,
  patch: Partial<AssistantMessage>,
): Message[] | null {
  const existing = messages[idx];
  // Both guards needed: undefined (strict index access) + role check
  if (existing === undefined || existing.role !== "assistant") return null;
  const updated: AssistantMessage = { ...existing, ...patch };
  return [
    ...messages.slice(0, idx),
    updated,
    ...messages.slice(idx + 1),
  ];
}

export const useMessageStore = create<MessageState>()((set, get) => ({
  messages: [],
  activeBranches: {},

  addUserMessage(content, attachments = [], chips = []) {
    const id = crypto.randomUUID();
    const msg: UserMessage = {
      id,
      role: "user",
      content,
      attachments,
      mentionChips: chips,
      createdAt: Date.now(),
      siblingIds: [id],
    };
    set((state) => ({ messages: [...state.messages, msg] }));
    return id;
  },

  addAssistantMessage(messageId, model) {
    const msg: AssistantMessage = {
      id: messageId,
      role: "assistant",
      content: "",
      model,
      status: "streaming",
      createdAt: Date.now(),
      siblingIds: [messageId],
    };
    set((state) => ({ messages: [...state.messages, msg] }));
  },

  appendChunk(messageId, text) {
    set((state) => {
      const idx = state.messages.findIndex((m) => m.id === messageId);
      // T-03-01: no-op if id not found — guards against fabricated event ids
      if (idx === -1) return state;
      const existing = state.messages[idx];
      if (existing === undefined || existing.role !== "assistant") return state;
      // Create new object reference — required for React re-render detection
      const updated: AssistantMessage = {
        ...existing,
        content: existing.content + text,
      };
      const messages = [
        ...state.messages.slice(0, idx),
        updated,
        ...state.messages.slice(idx + 1),
      ];
      return { messages };
    });
  },

  completeMessage(messageId) {
    set((state) => {
      const idx = state.messages.findIndex((m) => m.id === messageId);
      if (idx === -1) return state;
      const updated = updateAssistantAt(state.messages, idx, { status: "complete" });
      return updated ? { messages: updated } : state;
    });
  },

  interruptMessage(messageId) {
    set((state) => {
      const idx = state.messages.findIndex((m) => m.id === messageId);
      if (idx === -1) return state;
      const updated = updateAssistantAt(state.messages, idx, { status: "interrupted" });
      return updated ? { messages: updated } : state;
    });
  },

  errorMessage(messageId, _error) {
    set((state) => {
      const idx = state.messages.findIndex((m) => m.id === messageId);
      if (idx === -1) return state;
      const updated = updateAssistantAt(state.messages, idx, { status: "error" });
      return updated ? { messages: updated } : state;
    });
  },

  clearMessages() {
    set({ messages: [], activeBranches: {} });
  },

  loadMessages(storedMessages) {
    const messages: Message[] = storedMessages.map((msg) => {
      const siblingIds = msg.sibling_ids ?? [msg.id];
      if (msg.role === "user") {
        return {
          id: msg.id,
          role: "user" as const,
          content: msg.content,
          attachments: [],
          mentionChips: [],
          createdAt: msg.created_at,
          parentId: msg.parent_id ?? undefined,
          siblingIds,
        };
      } else if (msg.role === "assistant") {
        return {
          id: msg.id,
          role: "assistant" as const,
          content: msg.content,
          model: msg.model ?? "",
          status: "complete" as const,
          createdAt: msg.created_at,
          parentId: msg.parent_id ?? undefined,
          siblingIds,
        };
      } else {
        return {
          id: msg.id,
          role: "system" as const,
          content: msg.content,
          createdAt: msg.created_at,
        };
      }
    });

    // Build activeBranches: for each branch point, default to the last sibling
    const activeBranches: Record<string, string> = {};
    for (const msg of messages) {
      if (msg.role === "system") continue;
      const siblings = "siblingIds" in msg ? msg.siblingIds : undefined;
      if (siblings && siblings.length > 1) {
        const branchKey = siblings[0];
        if (branchKey && !activeBranches[branchKey]) {
          // Default to the last sibling (most recent regeneration)
          activeBranches[branchKey] = siblings[siblings.length - 1]!;
        }
      }
    }

    set({ messages, activeBranches });
  },

  editMessage(messageId, newContent) {
    const state = get();
    const idx = state.messages.findIndex((m) => m.id === messageId);
    // T-04-04: validate messageId exists before creating sibling
    if (idx === -1) return "";

    const original = state.messages[idx];
    if (original === undefined) return "";

    const newId = crypto.randomUUID();

    // Build updated siblingIds from original (defensive fallback for Phase 3 messages)
    const originalSiblingIds = getSiblingIds(original);
    const updatedSiblingIds = [...originalSiblingIds, newId];

    // Create new UserMessage sibling
    const newMsg: UserMessage = {
      id: newId,
      role: "user",
      content: newContent,
      attachments: original.role === "user" ? original.attachments : [],
      mentionChips: original.role === "user" ? original.mentionChips : [],
      createdAt: Date.now(),
      parentId: original.role === "user" ? original.parentId : undefined,
      siblingIds: updatedSiblingIds,
    };

    // Update original message's siblingIds
    const updatedOriginal = { ...original, siblingIds: updatedSiblingIds };

    // Keep messages up to and including the original position (with updated siblingIds),
    // remove everything after the edit point, then append the new message
    const messagesBefore = state.messages.slice(0, idx).map((m) => {
      // Update any sibling that shares the same siblingIds group
      if (m.id === original.id) return updatedOriginal;
      return m;
    });

    set({
      messages: [...messagesBefore, updatedOriginal, newMsg],
    });

    return newId;
  },

  regenerateMessage(messageId) {
    const state = get();
    const idx = state.messages.findIndex((m) => m.id === messageId);
    // T-04-06: validate messageId exists and is assistant role
    if (idx === -1) return "";

    const original = state.messages[idx];
    if (original === undefined || original.role !== "assistant") return "";

    const newId = crypto.randomUUID();

    // Build updated siblingIds (defensive fallback for Phase 3 messages)
    const originalSiblingIds = original.siblingIds ?? [original.id];
    const updatedSiblingIds = [...originalSiblingIds, newId];

    // Create new AssistantMessage sibling with streaming status
    const newMsg: AssistantMessage = {
      id: newId,
      role: "assistant",
      content: "",
      model: original.model,
      status: "streaming",
      createdAt: Date.now(),
      parentId: original.parentId,
      siblingIds: updatedSiblingIds,
    };

    // Update original message's siblingIds
    const updatedOriginal: AssistantMessage = { ...original, siblingIds: updatedSiblingIds };

    // Replace original in the array and append new sibling after it
    const messages = state.messages.map((m) =>
      m.id === messageId ? updatedOriginal : m,
    );
    messages.push(newMsg);

    set({ messages });

    return newId;
  },

  switchBranch(messageId, targetSiblingId) {
    const state = get();
    const msg = state.messages.find((m) => m.id === messageId);
    if (msg === undefined) return;

    // T-04-05: validate targetSiblingId is in siblingIds
    const siblingIds = getSiblingIds(msg);
    if (!siblingIds.includes(targetSiblingId)) return;

    // Use siblingIds[0] as the branch key (consistent with filterByActiveBranches)
    const branchKey = siblingIds[0];
    if (branchKey === undefined) return;

    // Update activeBranches to map the branch point to the target sibling
    set({
      activeBranches: {
        ...state.activeBranches,
        [branchKey]: targetSiblingId,
      },
    });
  },

  getBranchInfo(messageId) {
    const state = get();
    const msg = state.messages.find((m) => m.id === messageId);
    if (msg === undefined) {
      return { current: 0, total: 0, siblingIds: [] };
    }

    // Defensive fallback for Phase 3 messages without siblingIds
    const siblingIds = getSiblingIds(msg);
    const current = siblingIds.indexOf(messageId) + 1; // 1-based for display
    const total = siblingIds.length;

    return { current, total, siblingIds };
  },

  truncateAfter(keepMessageIds) {
    const keepSet = new Set(keepMessageIds);
    set((state) => ({
      messages: state.messages.filter((m) => keepSet.has(m.id)),
    }));
  },
}));
