/**
 * memory-inspector-store.ts — Zustand store for the MemoryInspector panel.
 *
 * Controls open/closed state and tracks the currently inspected citation
 * target. On show(), fires an IPC fetch (stubbed until backend lands) and
 * populates InspectorContent for the panel to render.
 *
 * State shape:
 *   open       — whether the sheet is visible
 *   target     — the CitationToken being inspected (null when closed)
 *   content    — resolved inspector content (null while loading)
 *   loading    — true during IPC fetch
 *
 * @module
 */
import { create } from "zustand";
import type { CitationToken } from "@/lib/citation-parser";
import {
  episodeGet,
  scratchpadGet,
  artifactGetHunk,
} from "@/ipc/citation-stubs";

/** Resolved content for a citation — shape varies by kind. */
export interface InspectorContent {
  /** Raw text / JSON string to display. */
  body: string;
  /** Optional human-readable title for the panel header. */
  title: string;
}

interface MemoryInspectorState {
  /** Whether the inspector sheet is open. */
  open: boolean;
  /** The citation token that was clicked (null when closed). */
  target: CitationToken | null;
  /** Resolved content from IPC (null while loading or when closed). */
  content: InspectorContent | null;
  /** True during IPC fetch. */
  loading: boolean;

  /**
   * Open the inspector for the given citation token.
   * Fires IPC fetch immediately; sets loading until resolved.
   */
  show(target: CitationToken): void;

  /** Close the inspector and clear state. */
  hide(): void;
}

export const useMemoryInspectorStore = create<MemoryInspectorState>()(
  (set, get) => ({
    open: false,
    target: null,
    content: null,
    loading: false,

    show(target: CitationToken) {
      // Avoid refetch if same target is already open
      const current = get().target;
      if (current && current.raw === target.raw && get().open) return;

      set({ open: true, target, content: null, loading: true });

      // Fire IPC fetch (stubbed — real backend wiring is a follow-up)
      fetchInspectorContent(target)
        .then((content) => {
          // Only update if the target hasn't changed while we were fetching
          if (get().target?.raw === target.raw) {
            set({ content, loading: false });
          }
        })
        .catch(() => {
          if (get().target?.raw === target.raw) {
            set({
              content: {
                title: `${target.kind}:${target.id}`,
                body: "(failed to load — backend not yet wired)",
              },
              loading: false,
            });
          }
        });
    },

    hide() {
      set({ open: false, target: null, content: null, loading: false });
    },
  }),
);

/**
 * Route citation target to the correct IPC stub.
 * Returns a promise that resolves to InspectorContent.
 */
async function fetchInspectorContent(
  target: CitationToken,
): Promise<InspectorContent> {
  switch (target.kind) {
    case "scratchpad": {
      const line = parseInt(target.id, 10);
      const result = await scratchpadGet(target.id, isNaN(line) ? 0 : line);
      return {
        title: `Scratchpad line ${target.id}`,
        body: typeof result === "string" ? result : JSON.stringify(result, null, 2),
      };
    }

    case "ep": {
      const result = await episodeGet(target.id);
      return {
        title: `Episode ${target.id}`,
        body: typeof result === "string" ? result : JSON.stringify(result, null, 2),
      };
    }

    case "artifact": {
      // id format: "src/foo.rs#10-20" — split on last '#'
      const hashIdx = target.id.lastIndexOf("#");
      const path = hashIdx >= 0 ? target.id.slice(0, hashIdx) : target.id;
      const range = hashIdx >= 0 ? target.id.slice(hashIdx + 1) : "";
      const result = await artifactGetHunk(path, range);
      return {
        title: `Artifact ${path}${range ? ` #${range}` : ""}`,
        body: typeof result === "string" ? result : JSON.stringify(result, null, 2),
      };
    }
  }
}
