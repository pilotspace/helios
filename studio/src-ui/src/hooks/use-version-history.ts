/**
 * useVersionHistory -- fetches and manages version history for an artifact.
 *
 * Provides:
 * - Fetch version history on mount via `commands.artifactVersions`
 * - Select a version (loads its content via `commands.artifactGetVersion`)
 * - Toggle compare version (Cmd+click for two-version selection)
 * - Name a version (client-side only in v1, max 32 chars)
 * - Computed: recentVersions (last 5), olderVersions (rest)
 *
 * Pure helpers (splitVersions, mapVersionResponse, formatVersionLabel,
 * truncateName) are exported for unit testing.
 *
 * @module
 */
import { useEffect, useState, useCallback, useRef } from "react";
import { useArtifactStore, type VersionInfo } from "../stores/artifact-store";
import type { VersionInfoResponse } from "../ipc/bindings";

// ---------------------------------------------------------------------------
// Pure helpers (exported for testing)
// ---------------------------------------------------------------------------

/**
 * Partition versions into recent (last `max`) and older (the rest).
 * Assumes `versions` is sorted by `version_number` ascending.
 */
export function splitVersions(
  versions: VersionInfo[],
  max: number,
): { recent: VersionInfo[]; older: VersionInfo[] } {
  if (versions.length <= max) {
    return { recent: versions, older: [] };
  }
  const cutoff = versions.length - max;
  return {
    recent: versions.slice(cutoff),
    older: versions.slice(0, cutoff),
  };
}

/**
 * Convert a backend VersionInfoResponse to the store's VersionInfo type.
 * Adds `name: null` since the backend doesn't track user-assigned names in v1.
 */
export function mapVersionResponse(response: VersionInfoResponse): VersionInfo {
  return {
    version_id: response.version_id,
    version_number: response.version_number,
    created_by: response.created_by,
    created_at: response.created_at,
    description: response.description ?? null,
    name: null,
  };
}

/**
 * Produce a display label for a version tab.
 * - Named version: return name (truncated to 32 chars)
 * - User-created: "v{N} (you)"
 * - Agent-created: "v{N}"
 */
export function formatVersionLabel(version: VersionInfo): string {
  if (version.name !== null && version.name !== "") {
    return truncateName(version.name, 32);
  }
  const base = `v${version.version_number}`;
  return version.created_by === "user" ? `${base} (you)` : base;
}

/**
 * Truncate a string to `maxLen` chars, appending "..." if truncated.
 */
export function truncateName(name: string, maxLen: number): string {
  if (name.length <= maxLen) return name;
  return name.slice(0, maxLen) + "...";
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** Maximum number of recent version tabs shown in the timeline. */
const MAX_RECENT_VERSIONS = 5;

// ---------------------------------------------------------------------------
// Hook
// ---------------------------------------------------------------------------

export interface UseVersionHistoryReturn {
  /** All versions for the artifact (sorted by version_number ascending). */
  versions: VersionInfo[];
  /** Last 5 versions (visible as tabs). */
  recentVersions: VersionInfo[];
  /** Versions older than the last 5 (shown in History strip). */
  olderVersions: VersionInfo[];
  /** Currently active (selected) version ID. */
  activeVersionId: string | null;
  /** Second version selected for comparison (Cmd+click). */
  compareVersionId: string | null;
  /** Whether version history is currently being fetched. */
  isLoading: boolean;
  /** Select a version (loads its content via IPC). */
  handleSelectVersion: (versionId: string) => void;
  /** Toggle a version for comparison (Cmd+click). */
  handleToggleCompare: (versionId: string) => void;
  /** Assign a name to a version (max 32 chars, client-side only). */
  handleNameVersion: (versionId: string, name: string) => void;
}

/**
 * Hook for managing version history of an artifact.
 * Fetches versions on mount and re-fetches when tab's versionId changes
 * (indicating an ArtifactUpdated event created a new version).
 */
export function useVersionHistory(
  artifactId: string | undefined,
): UseVersionHistoryReturn {
  const [isLoading, setIsLoading] = useState(false);
  const prevVersionIdRef = useRef<string | null>(null);

  // Store selectors
  const versions = useArtifactStore((s) =>
    artifactId ? s.getVersionHistory(artifactId) : [],
  );
  const activeVersionId = useArtifactStore((s) =>
    artifactId ? s.getActiveVersionId(artifactId) : null,
  );
  const compareVersionId = useArtifactStore((s) =>
    artifactId ? s.getCompareVersionId(artifactId) : null,
  );

  // Get the tab's current versionId (changes when ArtifactUpdated fires)
  const tabVersionId = useArtifactStore((s) => {
    if (!artifactId) return null;
    const tab = s.tabs.find((t) => t.artifactId === artifactId);
    return tab?.versionId ?? null;
  });

  // Store actions
  const setVersionHistory = useArtifactStore((s) => s.setVersionHistory);
  const selectVersion = useArtifactStore((s) => s.selectVersion);
  const setContent = useArtifactStore((s) => s.setContent);
  const toggleCompareVersion = useArtifactStore(
    (s) => s.toggleCompareVersion,
  );
  const nameVersion = useArtifactStore((s) => s.nameVersion);

  // Fetch version history on mount and when tabVersionId changes
  useEffect(() => {
    if (!artifactId) return;

    // Only re-fetch if tabVersionId actually changed (avoid duplicate fetches)
    if (prevVersionIdRef.current === tabVersionId && versions.length > 0) {
      return;
    }
    prevVersionIdRef.current = tabVersionId;

    let cancelled = false;
    setIsLoading(true);

    import("../ipc/bindings")
      .then(({ commands }) => commands.artifactVersions(artifactId))
      .then((result) => {
        if (cancelled) return;
        if (result.status === "ok") {
          const mapped = result.data.map(mapVersionResponse);
          setVersionHistory(artifactId, mapped);
        }
      })
      .catch(() => {
        // Fire-and-forget: version history fetch failure is non-fatal.
        // Timeline will show empty/stale state.
      })
      .finally(() => {
        if (!cancelled) setIsLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [artifactId, tabVersionId, setVersionHistory, versions.length]);

  // Computed splits
  const { recent: recentVersions, older: olderVersions } = splitVersions(
    versions,
    MAX_RECENT_VERSIONS,
  );

  // Select a version: load its content via IPC and update store
  const handleSelectVersion = useCallback(
    (versionId: string) => {
      if (!artifactId) return;
      selectVersion(artifactId, versionId);

      // Load the version's content
      import("../ipc/bindings")
        .then(({ commands }) =>
          commands.artifactGetVersion(artifactId, versionId),
        )
        .then((result) => {
          if (result.status === "ok") {
            setContent(
              artifactId,
              result.data.content,
              result.data.content.length,
            );
          }
        })
        .catch(() => {
          // Fire-and-forget: version content fetch failure is non-fatal.
        });
    },
    [artifactId, selectVersion, setContent],
  );

  // Toggle compare version (Cmd+click)
  const handleToggleCompare = useCallback(
    (versionId: string) => {
      if (!artifactId) return;
      toggleCompareVersion(artifactId, versionId);
    },
    [artifactId, toggleCompareVersion],
  );

  // Name a version (max 32 chars, client-side only)
  const handleNameVersion = useCallback(
    (versionId: string, name: string) => {
      if (!artifactId) return;
      const truncated = truncateName(name.trim(), 32);
      nameVersion(artifactId, versionId, truncated);
    },
    [artifactId, nameVersion],
  );

  return {
    versions,
    recentVersions,
    olderVersions,
    activeVersionId,
    compareVersionId,
    isLoading,
    handleSelectVersion,
    handleToggleCompare,
    handleNameVersion,
  };
}
