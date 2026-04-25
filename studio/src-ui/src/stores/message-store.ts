/**
 * Zustand store for conversation messages.
 *
 * Manages the ordered list of UserMessage, AssistantMessage, and SystemMessage
 * objects. All mutations produce new object references (no in-place mutation)
 * so React re-renders correctly on state changes.
 *
 * Cross-store access: useStreamStore reads this store via getState().
 */
import { create } from "zustand";
import type { Message, UserMessage, AssistantMessage, Attachment, MentionChip } from "../types/chat";

interface MessageState {
  /** Ordered list of conversation messages. */
  messages: Message[];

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

export const useMessageStore = create<MessageState>()((set) => ({
  messages: [],

  addUserMessage(content, attachments = [], chips = []) {
    const id = crypto.randomUUID();
    const msg: UserMessage = {
      id,
      role: "user",
      content,
      attachments,
      mentionChips: chips,
      createdAt: Date.now(),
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
    set({ messages: [] });
  },
}));
