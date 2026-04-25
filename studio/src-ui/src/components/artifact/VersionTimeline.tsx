/**
 * VersionTimeline -- horizontal strip above artifact content with version tabs.
 *
 * Shows up to 5 recent version tabs. If more versions exist, a "History"
 * toggle button appears on the right edge to open the HistoryStrip panel.
 *
 * When two versions are selected (active + compare via Cmd+click), a
 * "Compare" button appears to enter diff mode.
 *
 * Layout: 28px height, `--bg-panel` background, border-bottom `--border-subtle`.
 * Always renders (even with single version -- shows "v1" tab).
 *
 * Pure helpers (shouldShowHistoryButton, shouldShowCompareButton) are
 * exported for unit testing.
 *
 * @module
 */
import { useState, useCallback } from "react";
import { useVersionHistory } from "../../hooks/use-version-history";
import { useArtifactStore, type VersionInfo } from "../../stores/artifact-store";
import { VersionTab } from "./VersionTab";
import { HistoryStrip } from "./HistoryStrip";

// ---------------------------------------------------------------------------
// Pure helpers (exported for testing)
// ---------------------------------------------------------------------------

/**
 * Whether the "History" toggle button should render.
 * True when there are more than 5 versions total.
 */
export function shouldShowHistoryButton(versions: VersionInfo[]): boolean {
  return versions.length > 5;
}

/**
 * Whether the "Compare" button should render.
 * True when both an active version and a compare version are selected.
 */
export function shouldShowCompareButton(
  activeVersionId: string | null,
  compareVersionId: string | null,
): boolean {
  return activeVersionId !== null && compareVersionId !== null;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

interface VersionTimelineProps {
  /** Artifact ID to show version history for. */
  artifactId: string;
}

/**
 * Horizontal version timeline strip with up to 5 recent version tabs,
 * optional History strip for older versions, and Compare button for
 * two-version diff selection.
 */
export function VersionTimeline({ artifactId }: VersionTimelineProps) {
  const [historyOpen, setHistoryOpen] = useState(false);

  const {
    versions,
    recentVersions,
    olderVersions,
    activeVersionId,
    compareVersionId,
    handleSelectVersion,
    handleToggleCompare,
    handleNameVersion,
  } = useVersionHistory(artifactId);

  // Store actions for entering diff mode
  const enterDiffMode = useArtifactStore((s) => s.enterDiffMode);

  // Toggle history strip
  const toggleHistory = useCallback(() => {
    setHistoryOpen((prev) => !prev);
  }, []);

  // Handle Compare button click
  const handleCompare = useCallback(() => {
    if (activeVersionId && compareVersionId) {
      enterDiffMode(artifactId, compareVersionId, activeVersionId);
    }
  }, [artifactId, activeVersionId, compareVersionId, enterDiffMode]);

  // Handle version selection from history strip
  const handleHistorySelect = useCallback(
    (versionId: string) => {
      handleSelectVersion(versionId);
      setHistoryOpen(false);
    },
    [handleSelectVersion],
  );

  // Don't render if no versions loaded yet
  if (versions.length === 0) {
    return null;
  }

  const showHistory = shouldShowHistoryButton(versions);
  const showCompare = shouldShowCompareButton(activeVersionId, compareVersionId);

  return (
    <div
      data-testid="version-timeline"
      className="flex items-center relative border-b border-[var(--color-border-subtle)]"
      style={{
        height: "28px",
        minHeight: "28px",
        background: "var(--color-bg-panel)",
      }}
      role="tablist"
      aria-label="Version timeline"
    >
      {/* Version tabs (recent, newest on right) */}
      <div className="flex items-center flex-1 min-w-0 overflow-hidden">
        {recentVersions.map((version) => (
          <VersionTab
            key={version.version_id}
            version={version}
            isActive={version.version_id === activeVersionId}
            isCompare={version.version_id === compareVersionId}
            onSelect={() => handleSelectVersion(version.version_id)}
            onCmdSelect={() => handleToggleCompare(version.version_id)}
            onNameVersion={(name) =>
              handleNameVersion(version.version_id, name)
            }
            panelId={`artifact-content-${artifactId}`}
          />
        ))}
      </div>

      {/* Right-side controls */}
      <div className="flex items-center gap-[var(--spacing-xs)] px-[var(--spacing-xs)]">
        {/* Compare button */}
        {showCompare && (
          <button
            type="button"
            onClick={handleCompare}
            className="cursor-pointer select-none whitespace-nowrap rounded-[var(--radius-sm)] px-[var(--spacing-sm)] hover:bg-[var(--color-bg-raised)] transition-colors"
            style={{
              height: "22px",
              lineHeight: "22px",
              fontSize: "12px",
              fontWeight: 450,
              color: "var(--color-accent, oklch(75% 0.18 250))",
              background: "transparent",
              border: "1px solid var(--color-accent, oklch(75% 0.18 250))",
              transitionDuration: "var(--duration-fast, 100ms)",
            }}
            data-testid="compare-button"
          >
            Compare
          </button>
        )}

        {/* History toggle button */}
        {showHistory && (
          <button
            type="button"
            onClick={toggleHistory}
            className="cursor-pointer select-none whitespace-nowrap hover:underline"
            style={{
              fontSize: "12px",
              fontWeight: 450,
              color: "var(--color-fg-tertiary)",
              background: "transparent",
              border: "none",
            }}
            data-testid="history-toggle"
            aria-expanded={historyOpen}
            aria-controls="history-strip-panel"
          >
            History
          </button>
        )}
      </div>

      {/* History strip panel (slides in from right) */}
      {showHistory && (
        <HistoryStrip
          versions={olderVersions}
          isOpen={historyOpen}
          onToggle={toggleHistory}
          onSelect={handleHistorySelect}
        />
      )}
    </div>
  );
}
