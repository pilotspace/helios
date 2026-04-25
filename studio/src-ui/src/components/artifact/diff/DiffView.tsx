/**
 * DiffView -- full-width diff container that replaces artifact content
 * when diffState.active is true.
 *
 * Renders DiffHeader at top, then conditionally SideBySideDiff or InlineDiff
 * based on the layoutMode from useDiffView. Handles empty state (no changes),
 * loading state, and error/timeout state.
 *
 * Animation: 200ms easeOutQuint fade+translate on open.
 * Accessibility: aria-label with artifact title and version range.
 *
 * @module
 */
import { useState, useEffect } from "react";
import { useDiffView } from "../../../hooks/use-diff-view";
import { useArtifactStore } from "../../../stores/artifact-store";
import { DiffHeader } from "./DiffHeader";
import { SideBySideDiff } from "./SideBySideDiff";
import { InlineDiff } from "./InlineDiff";

// ---------------------------------------------------------------------------
// Pure helpers (exported for testing)
// ---------------------------------------------------------------------------

/**
 * Determine the display state for the diff view.
 */
export function pickDiffDisplayState(opts: {
  isLoading: boolean;
  error: string | null;
  hunkCount: number;
  isActive: boolean;
}): "loading" | "error" | "empty" | "diff" | "inactive" {
  if (!opts.isActive) return "inactive";
  if (opts.isLoading) return "loading";
  if (opts.error !== null) return "error";
  if (opts.hunkCount === 0) return "empty";
  return "diff";
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

interface DiffViewProps {
  /** Artifact ID to show diff for. */
  artifactId: string;
}

/**
 * Main diff view container. Replaces the renderer content area
 * when diff mode is active for the given artifact.
 */
export function DiffView({ artifactId }: DiffViewProps) {
  const {
    diffState,
    layoutMode,
    setLayoutMode,
    handleAcceptHunk,
    handleRejectHunk,
    handleAcceptAll,
    handleRejectAll,
    handleApply,
    handleBack,
    isLoading,
    error,
  } = useDiffView(artifactId);

  // Get version info for display labels
  const versionHistory = useArtifactStore((s) =>
    s.getVersionHistory(artifactId),
  );
  const activeTab = useArtifactStore((s) => {
    const tab = s.tabs.find((t) => t.artifactId === artifactId);
    return tab ?? null;
  });

  // Old and new content for side-by-side view
  const [oldContent, setOldContent] = useState("");
  const [newContent, setNewContent] = useState("");

  // Fetch version contents when diff state changes
  useEffect(() => {
    if (!diffState.active || !diffState.fromVersionId || !diffState.toVersionId)
      return;

    let cancelled = false;

    import("../../../ipc/bindings")
      .then(({ commands }) =>
        Promise.all([
          commands.artifactGetVersion(artifactId, diffState.fromVersionId!),
          commands.artifactGetVersion(artifactId, diffState.toVersionId!),
        ]),
      )
      .then(([oldResult, newResult]) => {
        if (cancelled) return;
        if (oldResult.status === "ok") setOldContent(oldResult.data.content);
        if (newResult.status === "ok") setNewContent(newResult.data.content);
      })
      .catch(() => {
        // Non-fatal: content fetch failure doesn't break diff view
      });

    return () => {
      cancelled = true;
    };
  }, [
    artifactId,
    diffState.active,
    diffState.fromVersionId,
    diffState.toVersionId,
  ]);

  // Version labels
  const fromVersion = versionHistory.find(
    (v) => v.version_id === diffState.fromVersionId,
  );
  const toVersion = versionHistory.find(
    (v) => v.version_id === diffState.toVersionId,
  );
  const fromLabel = fromVersion ? `v${fromVersion.version_number}` : "old";
  const toLabel = toVersion ? `v${toVersion.version_number}` : "new";

  const displayState = pickDiffDisplayState({
    isLoading,
    error,
    hunkCount: diffState.hunks.length,
    isActive: diffState.active,
  });

  // Handle Accept All: accept all then apply
  const onAcceptAll = async () => {
    handleAcceptAll();
    // Small delay for store update to propagate, then apply
    await new Promise((r) => setTimeout(r, 50));
    await handleApply();
  };

  // Handle Reject All: reject all (handler already exits diff mode)
  const onRejectAll = () => {
    handleRejectAll();
  };

  if (displayState === "inactive") return null;

  return (
    <div
      data-testid="diff-view"
      className="flex flex-col h-full"
      style={{
        background: "var(--color-bg-deep)",
        animation:
          "diff-view-enter 200ms cubic-bezier(0.22, 1, 0.36, 1) forwards",
      }}
      aria-label={`Diff view: ${activeTab?.title ?? "artifact"}, ${fromLabel} to ${toLabel}`}
    >
      {/* Inline animation keyframes */}
      <style>
        {`
          @keyframes diff-view-enter {
            from {
              opacity: 0;
              transform: translateY(8px);
            }
            to {
              opacity: 1;
              transform: translateY(0);
            }
          }
          @media (prefers-reduced-motion: reduce) {
            @keyframes diff-view-enter {
              from { opacity: 1; transform: none; }
              to { opacity: 1; transform: none; }
            }
          }
        `}
      </style>

      {/* Header */}
      <DiffHeader
        fromVersion={fromLabel}
        toVersion={toLabel}
        layoutMode={layoutMode}
        onToggleLayout={setLayoutMode}
        onAcceptAll={onAcceptAll}
        onRejectAll={onRejectAll}
        onBack={handleBack}
      />

      {/* Content area */}
      <div className="flex-1 min-h-0 overflow-auto">
        {displayState === "loading" && (
          <div
            data-testid="diff-loading"
            className="flex items-center justify-center h-full"
          >
            <span
              className="text-[14px]"
              style={{ color: "var(--color-fg-tertiary)" }}
            >
              Computing diff...
            </span>
          </div>
        )}

        {displayState === "error" && (
          <div
            data-testid="diff-error"
            className="flex flex-col items-center justify-center h-full gap-[var(--spacing-md)]"
          >
            <span
              className="text-[14px]"
              style={{ color: "var(--color-fg-secondary)" }}
            >
              {error}
            </span>
            <div className="flex gap-[var(--spacing-sm)]">
              <button
                type="button"
                onClick={() => {
                  // Re-enter diff mode to trigger refetch
                  const store = useArtifactStore.getState();
                  if (diffState.fromVersionId && diffState.toVersionId) {
                    store.exitDiffMode(artifactId);
                    store.enterDiffMode(
                      artifactId,
                      diffState.fromVersionId,
                      diffState.toVersionId,
                    );
                  }
                }}
                className="rounded-[var(--radius-sm)] px-[var(--spacing-md)] py-[var(--spacing-xs)] text-[13px] font-[500] cursor-pointer"
                style={{
                  background: "var(--color-accent, oklch(75% 0.18 250))",
                  color: "var(--color-bg-deep, #000)",
                }}
              >
                Retry
              </button>
              <button
                type="button"
                onClick={handleBack}
                className="rounded-[var(--radius-sm)] px-[var(--spacing-md)] py-[var(--spacing-xs)] text-[13px] cursor-pointer hover:underline"
                style={{ color: "var(--color-fg-secondary)" }}
              >
                View raw versions
              </button>
            </div>
          </div>
        )}

        {displayState === "empty" && (
          <div
            data-testid="diff-empty"
            className="flex items-center justify-center h-full"
          >
            <span
              className="text-[14px]"
              style={{ color: "var(--color-fg-tertiary)" }}
            >
              No changes between these versions
            </span>
          </div>
        )}

        {displayState === "diff" && layoutMode === "side-by-side" && (
          <SideBySideDiff
            hunks={diffState.hunks}
            decisions={diffState.hunkDecisions}
            onAcceptHunk={handleAcceptHunk}
            onRejectHunk={handleRejectHunk}
            oldContent={oldContent}
            newContent={newContent}
          />
        )}

        {displayState === "diff" && layoutMode === "inline" && (
          <InlineDiff
            hunks={diffState.hunks}
            decisions={diffState.hunkDecisions}
            onAcceptHunk={handleAcceptHunk}
            onRejectHunk={handleRejectHunk}
          />
        )}
      </div>
    </div>
  );
}
