/**
 * Zustand store for memory management.
 *
 * Manages citation hits per assistant message (for inline citation chips)
 * and memory entries for the Settings panel (CRUD + search/filter).
 * All mutations produce new object references so React re-renders correctly.
 *
 * Cross-store access: future IPC hooks hydrate this store via
 * loadEntries() after memory_list IPC call, and setCitations() after
 * recalled StudioEvent dispatch.
 *
 * Deviation: clearMemory() added (Rule 2 — test isolation correctness).
 */
import { create } from "zustand";
import type { CitationHit, MemoryEntry } from "../types/memory";

/** Memory store state shape and actions. */
interface MemoryState {
  /** Citation hits keyed by assistant message id. */
  citationsByMessage: Record<string, CitationHit[]>;

  /** Memory entries for Settings panel display. */
  entries: MemoryEntry[];

  /** Current search query for filtering entries. */
  searchQuery: string;

  /**
   * Store citation hits for a message.
   * Pass empty array to clear citations for that message.
   *
   * @param messageId - Assistant message ID.
   * @param hits - Citation hits from memory recall.
   */
  setCitations(messageId: string, hits: CitationHit[]): void;

  /**
   * Retrieve citation hits for a message.
   * Returns empty array if no citations exist (never undefined).
   *
   * @param messageId - Assistant message ID.
   */
  getCitations(messageId: string): CitationHit[];

  /**
   * Replace the entire entries array (for IPC hydration).
   *
   * @param entries - New entries from backend.
   */
  loadEntries(entries: MemoryEntry[]): void;

  /**
   * Append a single entry to the entries array.
   *
   * @param entry - Memory entry to add.
   */
  addEntry(entry: MemoryEntry): void;

  /**
   * Remove an entry by id. No-op if not found.
   *
   * @param id - Entry ID to remove.
   */
  removeEntry(id: string): void;

  /**
   * Update entry content by id. No-op if not found.
   *
   * @param id - Entry ID to update.
   * @param content - New content string.
   */
  updateEntry(id: string, content: string): void;

  /**
   * Set the search query for filtering entries.
   *
   * @param query - Search string.
   */
  setSearchQuery(query: string): void;

  /**
   * Get entries filtered by the current search query.
   * Performs case-insensitive substring match on entry content.
   *
   * @returns Filtered entries array.
   */
  getFilteredEntries(): MemoryEntry[];

  /**
   * Reset store to empty state (test isolation + session switch).
   */
  clearMemory(): void;
}

export const useMemoryStore = create<MemoryState>()((set, get) => ({
  citationsByMessage: {},
  entries: [],
  searchQuery: "",

  setCitations(messageId, hits) {
    set((state) => ({
      citationsByMessage: {
        ...state.citationsByMessage,
        [messageId]: hits,
      },
    }));
  },

  getCitations(messageId) {
    return get().citationsByMessage[messageId] ?? [];
  },

  loadEntries(entries) {
    set({ entries });
  },

  addEntry(entry) {
    set((state) => ({
      entries: [...state.entries, entry],
    }));
  },

  removeEntry(id) {
    set((state) => {
      const exists = state.entries.some((e) => e.id === id);
      if (!exists) return state;
      return { entries: state.entries.filter((e) => e.id !== id) };
    });
  },

  updateEntry(id, content) {
    set((state) => {
      const idx = state.entries.findIndex((e) => e.id === id);
      if (idx === -1) return state;

      const existing = state.entries[idx];
      if (existing === undefined) return state;

      const updated: MemoryEntry = { ...existing, content };
      const entries = [
        ...state.entries.slice(0, idx),
        updated,
        ...state.entries.slice(idx + 1),
      ];
      return { entries };
    });
  },

  setSearchQuery(query) {
    set({ searchQuery: query });
  },

  getFilteredEntries() {
    const { entries, searchQuery } = get();
    if (searchQuery === "") return entries;
    const lower = searchQuery.toLowerCase();
    return entries.filter((e) => e.content.toLowerCase().includes(lower));
  },

  clearMemory() {
    set({ citationsByMessage: {}, entries: [], searchQuery: "" });
  },
}));
