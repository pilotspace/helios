/**
 * Zustand store for composer draft state.
 *
 * Manages the controlled textarea value, staged attachments, @mention chips,
 * and command menu visibility. canSend() is a derived read — not stored state.
 *
 * Attachment limit: MAX_IMAGE_ATTACHMENTS=10 applies only to type='image'.
 * File attachments (txt/md/pdf/csv) have no count cap in this plan.
 */
import { create } from "zustand";
import type { Attachment, MentionChip } from "../types/chat";
import { MAX_IMAGE_ATTACHMENTS } from "../types/chat";

interface ComposerState {
  /** Current text in the controlled textarea. */
  text: string;
  /** File/image attachments staged for the next message. */
  attachments: Attachment[];
  /** @mention chips staged for the next message. */
  mentionChips: MentionChip[];
  /** Whether the "/" slash command menu is open. */
  isSlashMenuOpen: boolean;
  /** Whether the "@" mention menu is open. */
  isMentionMenuOpen: boolean;

  /** Message ID being edited (edit-to-branch mode). Null when not editing. */
  editingMessageId: string | null;

  /** Index into user message history for ↑/↓ cycling. -1 = current draft. */
  historyIndex: number;

  /** Stashed prompt text (Ctrl+S to save, Ctrl+S again to restore). */
  stashedText: string | null;

  /** Update the textarea text. */
  setText(text: string): void;

  /**
   * Add an attachment to the staging list.
   *
   * For image-type attachments, enforces MAX_IMAGE_ATTACHMENTS=10 (CHAT-04 /
   * T-03-02 DoS mitigation). Returns false and does not add if the limit is
   * already reached. File-type attachments are always accepted.
   *
   * @returns true if the attachment was added; false if the image limit was hit.
   */
  addAttachment(attachment: Attachment): boolean;

  /** Remove an attachment by id. */
  removeAttachment(id: string): void;

  /** Add an @mention chip (supports artifact chips with artifactId + kind fields). */
  addChip(chip: MentionChip): void;

  /** Remove an @mention chip by id. */
  removeChip(id: string): void;

  /** Open or close the slash command menu. */
  setSlashMenuOpen(open: boolean): void;

  /** Open or close the @mention menu. */
  setMentionMenuOpen(open: boolean): void;

  /** Set the message being edited. Pass null to exit edit mode. */
  setEditingMessageId(id: string | null): void;

  /** Set history navigation index. */
  setHistoryIndex(index: number): void;

  /** Stash current text or restore stashed text. */
  toggleStash(): void;

  /** Clear text, attachments, chips, and close all menus. */
  reset(): void;

  /**
   * Derived: the composer has sendable content.
   *
   * True when text (trimmed) is non-empty OR at least one attachment is staged.
   */
  canSend(): boolean;
}

export const useComposerStore = create<ComposerState>()((set, get) => ({
  text: "",
  attachments: [],
  mentionChips: [],
  isSlashMenuOpen: false,
  isMentionMenuOpen: false,
  editingMessageId: null,
  historyIndex: -1,
  stashedText: null,

  setText(text) {
    set({ text });
  },

  addAttachment(attachment) {
    const { attachments } = get();
    // T-03-02: Enforce image count cap to prevent DoS via attachment flood
    if (attachment.type === "image") {
      const imageCount = attachments.filter((a) => a.type === "image").length;
      if (imageCount >= MAX_IMAGE_ATTACHMENTS) {
        return false;
      }
    }
    set((state) => ({ attachments: [...state.attachments, attachment] }));
    return true;
  },

  removeAttachment(id) {
    // T-03-20: revoke Object URL to prevent memory leak when removing image attachments
    const { attachments } = get();
    const target = attachments.find((a) => a.id === id);
    if (target?.thumbnailUrl) {
      URL.revokeObjectURL(target.thumbnailUrl);
    }
    set((state) => ({
      attachments: state.attachments.filter((a) => a.id !== id),
    }));
  },

  addChip(chip) {
    set((state) => ({ mentionChips: [...state.mentionChips, chip] }));
  },

  removeChip(id) {
    set((state) => ({
      mentionChips: state.mentionChips.filter((c) => c.id !== id),
    }));
  },

  setSlashMenuOpen(open) {
    set({ isSlashMenuOpen: open });
  },

  setMentionMenuOpen(open) {
    set({ isMentionMenuOpen: open });
  },

  setEditingMessageId(id) {
    set({ editingMessageId: id });
  },

  setHistoryIndex(index) {
    set({ historyIndex: index });
  },

  toggleStash() {
    const { text, stashedText } = get();
    if (stashedText !== null) {
      set({ text: stashedText, stashedText: null });
    } else if (text.trim()) {
      set({ text: "", stashedText: text });
    }
  },

  reset() {
    // T-03-20: revoke all thumbnail Object URLs before clearing attachments
    const { attachments } = get();
    for (const a of attachments) {
      if (a.thumbnailUrl) {
        URL.revokeObjectURL(a.thumbnailUrl);
      }
    }
    set({
      text: "",
      attachments: [],
      mentionChips: [],
      isSlashMenuOpen: false,
      isMentionMenuOpen: false,
      editingMessageId: null,
      historyIndex: -1,
      stashedText: null,
    });
  },

  canSend() {
    const { text, attachments } = get();
    return text.trim().length > 0 || attachments.length > 0;
  },
}));
