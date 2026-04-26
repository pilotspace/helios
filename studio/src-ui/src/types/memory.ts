/**
 * Memory type definitions for the Helios Studio memory surface.
 *
 * Provides interfaces for citation hits (inline memory attribution),
 * memory entries (Settings panel CRUD), and memory settings (storage config).
 *
 * These types are consumed by:
 * - `stores/memory-store.ts` — Zustand state management
 * - `lib/memory-toast.tsx` — toast-with-undo utility
 * - Citation chip / expansion panel components (future plans)
 *
 * Stub file: interfaces only, no implementation. Exists so test imports resolve.
 */

// RED gate stub: types only, no store implementation yet.
// Tests import these types to assert shape; store tests will fail
// because memory-store.ts does not exist yet.

export interface CitationHit {
  source_title: string;
  snippet: string;
  hlc_timestamp: number;
  relevance_score: number;
}

export interface MemoryEntry {
  id: string;
  content: string;
  summary: string;
  project_id: string;
  source: string;
  valid_time: number;
  transaction_time: number;
  superseded_at: number | null;
}

export interface MemorySettings {
  storage_path: string | null;
  paused_projects: string[];
  global_memory_enabled: boolean;
}
