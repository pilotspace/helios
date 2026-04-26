/**
 * Zustand store for memory management — RED gate stub.
 *
 * This file provides the bare minimum exported symbol so test imports resolve.
 * All methods throw or return wrong values — tests MUST fail.
 */
import { create } from "zustand";
import type { CitationHit, MemoryEntry } from "../types/memory";

interface MemoryState {
  citationsByMessage: Record<string, CitationHit[]>;
  entries: MemoryEntry[];
  searchQuery: string;
  setCitations(messageId: string, hits: CitationHit[]): void;
  getCitations(messageId: string): CitationHit[];
  loadEntries(entries: MemoryEntry[]): void;
  addEntry(entry: MemoryEntry): void;
  removeEntry(id: string): void;
  updateEntry(id: string, content: string): void;
  setSearchQuery(query: string): void;
  getFilteredEntries(): MemoryEntry[];
  clearMemory(): void;
}

export const useMemoryStore = create<MemoryState>()(() => ({
  citationsByMessage: {},
  entries: [],
  searchQuery: "",
  setCitations: () => { throw new Error("Not implemented"); },
  getCitations: () => { throw new Error("Not implemented"); },
  loadEntries: () => { throw new Error("Not implemented"); },
  addEntry: () => { throw new Error("Not implemented"); },
  removeEntry: () => { throw new Error("Not implemented"); },
  updateEntry: () => { throw new Error("Not implemented"); },
  setSearchQuery: () => { throw new Error("Not implemented"); },
  getFilteredEntries: () => { throw new Error("Not implemented"); },
  clearMemory: () => { throw new Error("Not implemented"); },
}));
