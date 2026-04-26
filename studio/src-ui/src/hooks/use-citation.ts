/**
 * Hook for subscribing to citation hits for a specific assistant message.
 *
 * Uses a Zustand selector to reactively subscribe to the
 * `citationsByMessage[messageId]` slice. Returns a stable empty array
 * reference when no citations exist to avoid unnecessary re-renders.
 *
 * @example
 * ```tsx
 * const citations = useCitation(message.id);
 * if (citations.length > 0) {
 *   return <CitationChip hits={citations} />;
 * }
 * ```
 */
import { useMemoryStore } from "../stores/memory-store";
import type { CitationHit } from "../types/memory";

/** Stable empty array to avoid new-reference re-renders in Zustand selector. */
const EMPTY_CITATIONS: CitationHit[] = [];

/**
 * Subscribe to citation hits for a specific assistant message.
 *
 * @param messageId - The assistant message ID to get citations for.
 * @returns Array of CitationHit objects, or stable empty array if none exist.
 */
export function useCitation(messageId: string): CitationHit[] {
  return useMemoryStore(
    (state) => state.citationsByMessage[messageId] ?? EMPTY_CITATIONS,
  );
}
