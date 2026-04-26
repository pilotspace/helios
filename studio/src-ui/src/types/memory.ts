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
 * All fields mirror the Lunaris Episode schema, adapted for frontend display.
 * `valid_time` and `transaction_time` are Unix milliseconds for bi-temporal queries.
 */

/** A single citation hit from memory recall, rendered in citation chips. */
export interface CitationHit {
  source_title: string;
  snippet: string;
  hlc_timestamp: number;
  relevance_score: number;
}

/** A memory entry for the Settings panel CRUD list. */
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

/** Global memory settings (storage path, paused projects, global toggle). */
export interface MemorySettings {
  storage_path: string | null;
  paused_projects: string[];
  global_memory_enabled: boolean;
}
