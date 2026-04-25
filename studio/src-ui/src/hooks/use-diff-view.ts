/**
 * useDiffView -- hook and pure helpers for artifact diff review.
 *
 * Provides:
 * - buildMergedContent: pure function to merge old/new content based on
 *   per-hunk accept/reject/pending decisions
 * - countChangedLines: sums insert + delete line counts for layout decision
 * - pickLayoutMode: auto-selects "inline" (<=10 changed lines) or
 *   "side-by-side" (>10 changed lines)
 * - createDiffController: imperative controller for fetch/apply/cancel
 *   (used by the React hook and testable without React)
 * - useDiffView: React hook composing store state + controller
 *
 * Threat mitigations:
 * - T-08-12: 5-second timeout on diff IPC calls
 * - T-08-13: buildMergedContent is a pure function with TDD coverage
 *
 * @module
 */
import { useEffect, useState, useCallback, useRef, useMemo } from "react";
import {
  useArtifactStore,
  type DiffHunkInfo,
  type HunkDecision,
  type DiffState,
} from "../stores/artifact-store";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Diff IPC timeout in milliseconds (T-08-12). */
const DIFF_TIMEOUT_MS = 5000;

/** Changed-line threshold for side-by-side layout. */
const SIDE_BY_SIDE_THRESHOLD = 10;

// ---------------------------------------------------------------------------
// Pure helpers (exported for testing)
// ---------------------------------------------------------------------------

/**
 * Build merged content from old content, applying per-hunk decisions.
 *
 * Rules:
 * - "equal" hunks: always include content
 * - "insert" + "accepted": include new lines
 * - "insert" + "rejected" or "pending": exclude (keep old = do nothing)
 * - "delete" + "accepted": exclude old lines (remove them)
 * - "delete" + "rejected" or "pending": keep old lines
 *
 * @param _oldContent - Full text of the old version (unused; hunk content is authoritative)
 * @param _newContent - Full text of the new version (unused; hunk content is authoritative)
 * @param hunks - Ordered diff hunks from the backend
 * @param decisions - Per-hunk decisions keyed by index
 * @returns Merged content string
 */
export function buildMergedContent(
  _oldContent: string,
  _newContent: string,
  hunks: DiffHunkInfo[],
  decisions: Record<number, HunkDecision>,
): string {
  const parts: string[] = [];

  for (let i = 0; i < hunks.length; i++) {
    const h = hunks[i]!;
    const decision = decisions[i] ?? "pending";

    switch (h.op) {
      case "equal":
        // Equal hunks always included
        parts.push(h.content);
        break;

      case "delete":
        if (decision === "accepted") {
          // Accepted delete: exclude old lines (don't emit content)
        } else {
          // Rejected/pending delete: keep old lines
          parts.push(h.content);
        }
        break;

      case "insert":
        if (decision === "accepted") {
          // Accepted insert: include new lines
          parts.push(h.content);
        } else {
          // Rejected/pending insert: exclude new lines (don't emit content)
        }
        break;

      default:
        // Unknown op: treat as equal (defensive)
        parts.push(h.content);
        break;
    }
  }

  return parts.join("");
}

/**
 * Count total changed (insert + delete) lines across all hunks.
 * Equal hunks are not counted.
 */
export function countChangedLines(hunks: DiffHunkInfo[]): number {
  let count = 0;
  for (const h of hunks) {
    if (h.op === "insert") {
      count += h.new_count;
    } else if (h.op === "delete") {
      count += h.old_count;
    }
  }
  return count;
}

/**
 * Auto-select layout mode based on changed line count.
 * <=10 changed lines -> "inline", >10 -> "side-by-side".
 */
export function pickLayoutMode(
  hunks: DiffHunkInfo[],
): "inline" | "side-by-side" {
  return countChangedLines(hunks) > SIDE_BY_SIDE_THRESHOLD
    ? "side-by-side"
    : "inline";
}

// ---------------------------------------------------------------------------
// Imperative controller (testable without React)
// ---------------------------------------------------------------------------

/** Result of a fetchDiff operation. */
export interface FetchDiffResult {
  /** Hunks returned by the backend (empty on error). */
  hunks: DiffHunkInfo[];
  /** Error message if the fetch failed (null on success). */
  error: string | null;
}

/**
 * Imperative controller for diff operations.
 * Decoupled from React for testability.
 */
export interface DiffController {
  /** Fetch diff hunks from the backend with 5s timeout. */
  fetchDiff: () => Promise<FetchDiffResult>;
  /** Clean up any pending timers. */
  cleanup: () => void;
}

/**
 * Create a diff controller for the given artifact ID.
 * Reads diff state from the store and calls IPC commands.
 */
export function createDiffController(artifactId: string): DiffController {
  let timeoutId: ReturnType<typeof setTimeout> | null = null;

  const fetchDiff = async (): Promise<FetchDiffResult> => {
    const diffState = useArtifactStore.getState().getDiffState(artifactId);
    if (!diffState.active || !diffState.fromVersionId || !diffState.toVersionId) {
      return { hunks: [], error: "Diff mode not active" };
    }

    try {
      const { commands } = await import("../ipc/bindings");

      // Race the IPC call against a 5-second timeout (T-08-12)
      const result = await Promise.race([
        commands.artifactDiff(
          artifactId,
          diffState.fromVersionId,
          diffState.toVersionId,
        ),
        new Promise<{ status: "error"; error: string }>((_, reject) => {
          timeoutId = setTimeout(() => {
            reject(new Error("Diff is taking longer than expected"));
          }, DIFF_TIMEOUT_MS);
        }),
      ]);

      // Clear timeout on success
      if (timeoutId !== null) {
        clearTimeout(timeoutId);
        timeoutId = null;
      }

      if (result.status === "ok") {
        // Coerce op: string to the union type at the boundary
        const hunks: DiffHunkInfo[] = result.data.map((h) => ({
          op: h.op as "insert" | "delete" | "equal",
          old_start: h.old_start,
          old_count: h.old_count,
          new_start: h.new_start,
          new_count: h.new_count,
          content: h.content,
        }));
        useArtifactStore.getState().setDiffHunks(artifactId, hunks);
        return { hunks, error: null };
      } else {
        return { hunks: [], error: result.error };
      }
    } catch (err) {
      // Clear timeout on error path
      if (timeoutId !== null) {
        clearTimeout(timeoutId);
        timeoutId = null;
      }
      const message =
        err instanceof Error ? err.message : "Unknown diff error";
      return { hunks: [], error: message };
    }
  };

  const cleanup = () => {
    if (timeoutId !== null) {
      clearTimeout(timeoutId);
      timeoutId = null;
    }
  };

  return { fetchDiff, cleanup };
}

// ---------------------------------------------------------------------------
// React hook
// ---------------------------------------------------------------------------

/** Layout mode for the diff view. */
export type LayoutMode = "inline" | "side-by-side";

/** Return type for the useDiffView hook. */
export interface UseDiffViewReturn {
  /** Current diff state from the store. */
  diffState: DiffState;
  /** Current layout mode (auto or user-overridden). */
  layoutMode: LayoutMode;
  /** Override layout mode manually. */
  setLayoutMode: (mode: LayoutMode) => void;
  /** Accept a specific hunk. */
  handleAcceptHunk: (hunkIndex: number) => void;
  /** Reject a specific hunk. */
  handleRejectHunk: (hunkIndex: number) => void;
  /** Accept all hunks. */
  handleAcceptAll: () => void;
  /** Reject all hunks. */
  handleRejectAll: () => void;
  /** Apply accepted hunks and create new version. */
  handleApply: () => Promise<void>;
  /** Exit diff mode, return to one-version view. */
  handleBack: () => void;
  /** Whether a diff fetch is in progress. */
  isLoading: boolean;
  /** Error message from fetch or apply, if any. */
  error: string | null;
}

/**
 * React hook for diff view functionality.
 *
 * Reads diff state from the artifact store, auto-fetches hunks when
 * diff mode is activated, and provides handlers for accept/reject/apply/back.
 */
export function useDiffView(artifactId: string): UseDiffViewReturn {
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [layoutOverride, setLayoutOverride] = useState<LayoutMode | null>(null);
  const fetchedRef = useRef(false);
  const controllerRef = useRef<DiffController | null>(null);

  // Store selectors
  const diffState = useArtifactStore((s) => s.getDiffState(artifactId));

  // Store actions
  const acceptHunk = useArtifactStore((s) => s.acceptHunk);
  const rejectHunk = useArtifactStore((s) => s.rejectHunk);
  const acceptAllHunks = useArtifactStore((s) => s.acceptAllHunks);
  const rejectAllHunks = useArtifactStore((s) => s.rejectAllHunks);
  const exitDiffMode = useArtifactStore((s) => s.exitDiffMode);
  const setContent = useArtifactStore((s) => s.setContent);

  // Computed layout mode
  const autoLayout = useMemo(
    () => pickLayoutMode(diffState.hunks),
    [diffState.hunks],
  );
  const layoutMode = layoutOverride ?? autoLayout;

  // Create controller on mount
  useEffect(() => {
    controllerRef.current = createDiffController(artifactId);
    return () => {
      controllerRef.current?.cleanup();
      controllerRef.current = null;
    };
  }, [artifactId]);

  // Auto-fetch hunks when diff mode activates with no hunks
  useEffect(() => {
    if (
      diffState.active &&
      diffState.hunks.length === 0 &&
      !fetchedRef.current &&
      !isLoading
    ) {
      fetchedRef.current = true;
      setIsLoading(true);
      setError(null);

      controllerRef.current
        ?.fetchDiff()
        .then((result) => {
          if (result.error) {
            setError(result.error);
          }
        })
        .catch(() => {
          setError("Failed to fetch diff");
        })
        .finally(() => {
          setIsLoading(false);
        });
    }
  }, [diffState.active, diffState.hunks.length, isLoading]);

  // Reset fetched flag when diff mode deactivates
  useEffect(() => {
    if (!diffState.active) {
      fetchedRef.current = false;
      setLayoutOverride(null);
      setError(null);
    }
  }, [diffState.active]);

  // Handlers
  const handleAcceptHunk = useCallback(
    (hunkIndex: number) => {
      acceptHunk(artifactId, hunkIndex);
    },
    [artifactId, acceptHunk],
  );

  const handleRejectHunk = useCallback(
    (hunkIndex: number) => {
      rejectHunk(artifactId, hunkIndex);
    },
    [artifactId, rejectHunk],
  );

  const handleAcceptAll = useCallback(() => {
    acceptAllHunks(artifactId);
  }, [artifactId, acceptAllHunks]);

  const handleRejectAll = useCallback(() => {
    rejectAllHunks(artifactId);
    exitDiffMode(artifactId);
  }, [artifactId, rejectAllHunks, exitDiffMode]);

  const handleApply = useCallback(async () => {
    const state = useArtifactStore.getState();
    const ds = state.getDiffState(artifactId);
    if (!ds.fromVersionId || !ds.toVersionId) return;

    try {
      const { commands } = await import("../ipc/bindings");

      // Fetch both version contents
      const [oldResult, newResult] = await Promise.all([
        commands.artifactGetVersion(artifactId, ds.fromVersionId),
        commands.artifactGetVersion(artifactId, ds.toVersionId),
      ]);

      if (oldResult.status !== "ok" || newResult.status !== "ok") {
        setError("Failed to fetch version contents for merge");
        return;
      }

      const merged = buildMergedContent(
        oldResult.data.content,
        newResult.data.content,
        ds.hunks,
        ds.hunkDecisions,
      );

      // Create new version with merged content
      const updateResult = await commands.artifactUpdate(
        artifactId,
        merged,
        "user",
        "Merged diff changes",
      );

      if (updateResult.status === "ok") {
        // Update tab content
        setContent(artifactId, merged, merged.length);
        exitDiffMode(artifactId);
      } else {
        setError("Failed to save merged content");
      }
    } catch (err) {
      setError(
        err instanceof Error ? err.message : "Failed to apply changes",
      );
    }
  }, [artifactId, exitDiffMode, setContent]);

  const handleBack = useCallback(() => {
    exitDiffMode(artifactId);
  }, [artifactId, exitDiffMode]);

  return {
    diffState,
    layoutMode,
    setLayoutMode: setLayoutOverride as (mode: LayoutMode) => void,
    handleAcceptHunk,
    handleRejectHunk,
    handleAcceptAll,
    handleRejectAll,
    handleApply,
    handleBack,
    isLoading,
    error,
  };
}
