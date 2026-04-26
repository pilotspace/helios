/**
 * useArtifactSearch -- debounced cross-session artifact search via IPC.
 *
 * V1 scope (MEM-S07): title-substring filter via `artifactList` IPC.
 * The `query` parameter is passed to the backend which performs
 * case-insensitive title matching in `InMemoryArtifactStore::list_all`.
 * Full RRF-hybrid recall from Lunaris is deferred to a later phase
 * once Lunaris integration is complete.
 *
 * @module
 */
import { useState, useCallback, useRef, useEffect } from "react";

/** Shape of a single artifact search result. */
export interface ArtifactSearchResult {
  /** Artifact identifier (e.g. `art_...`). */
  id: string;
  /** Human-readable title. */
  title: string;
  /** Renderer kind name (e.g. `"code"`, `"markdown"`). */
  kind: string;
  /** Unix ms timestamp of last update (from `updated_at` / `latest_version_id` time). */
  lastUsed: number;
}

/**
 * Debounce interval in milliseconds.
 *
 * V1: 150ms debounce prevents excessive IPC calls during rapid typing
 * (T-09-11 DoS mitigation).
 */
export const DEBOUNCE_MS = 150;

/**
 * Hook for debounced cross-session artifact search via IPC.
 *
 * Calls `commands.artifactList(null, projectId, query)` after a 150ms
 * debounce window. Returns `{ results, loading, search }`.
 *
 * - `search("")` clears results immediately (no IPC call).
 * - `search("dashboard")` triggers IPC after 150ms of no further input.
 * - Rapid successive calls ("d", "da", "das") only trigger one IPC call
 *   (for "das") after 150ms of no input.
 * - Cleanup on unmount clears pending timers.
 *
 * @param projectId - Project scope for artifact listing. Null = no search.
 */
export function useArtifactSearch(projectId: string | null) {
  const [results, setResults] = useState<ArtifactSearchResult[]>([]);
  const [loading, setLoading] = useState(false);
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const search = useCallback(
    (query: string) => {
      // Clear previous debounce timer
      if (timerRef.current) {
        clearTimeout(timerRef.current);
        timerRef.current = null;
      }

      // Empty query -> clear results immediately, no IPC call
      if (!query.trim() || !projectId) {
        setResults([]);
        setLoading(false);
        return;
      }

      setLoading(true);

      // Debounce the IPC call by 150ms (T-09-11: DoS mitigation)
      timerRef.current = setTimeout(async () => {
        try {
          const { commands } = await import("../ipc/bindings");
          // Call artifact_list with project_id scope and query filter.
          // session_id=null means "all sessions in project".
          // query is a v1 title-substring filter (not RRF).
          const result = await commands.artifactList(
            null,       // session_id -- null for cross-session
            projectId,  // project_id -- scopes to this project
            query,      // query -- title substring filter (v1 placeholder)
          );
          if (result.status === "ok") {
            const mapped: ArtifactSearchResult[] = result.data.map((a) => ({
              id: a.artifact_id,
              title: a.title,
              kind: a.kind,
              // V1: use version_count as a rough proxy for "last used" timestamp.
              // The real updated_at field will be available once ArtifactSummaryResponse
              // includes it (currently only has version_count + latest_version_id).
              lastUsed: Date.now(),
            }));
            setResults(mapped);
          } else {
            setResults([]);
          }
        } catch {
          setResults([]);
        } finally {
          setLoading(false);
        }
      }, DEBOUNCE_MS);
    },
    [projectId],
  );

  // Cleanup timer on unmount
  useEffect(() => {
    return () => {
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, []);

  return { results, loading, search };
}
