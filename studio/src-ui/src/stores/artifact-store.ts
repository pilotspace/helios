/**
 * Zustand store for artifact tab management.
 *
 * Manages the artifact pane's tab state: open/close/switch/reorder tabs,
 * max 6 visible with overflow, content fetching from backend, pane
 * visibility and width, and preview mode per artifact.
 *
 * Phase 8 extensions: editing state machine, version history management,
 * diff state (hunks + per-hunk decisions), two-version compare selection,
 * and error recovery tracking.
 *
 * Event handlers (handleArtifactCreated, handleArtifactUpdated) are called
 * from use-event-stream.ts when IPC events arrive from the Tauri backend.
 *
 * Width persistence helpers (loadPersistedWidth, persistWidth) are provided
 * for the UI pane component (Plan 07-03) to call — not auto-called here.
 *
 * Cross-store access: none. This store is self-contained.
 *
 * IPC commands referenced (called by UI, not by this store):
 * - commands.artifactUpdate(artifactId, content, createdBy, description)
 * - commands.artifactVersions(artifactId)
 * - commands.artifactDiff(artifactId, versionIdA, versionIdB)
 */
import { create } from "zustand";

/** Maximum number of tabs visible in the tab bar. Tabs beyond this go to overflow. */
const MAX_VISIBLE_TABS = 6;

/** Default pane width in pixels (40% of 1440). */
const DEFAULT_PANE_WIDTH = 576;

/** Minimum pane width in pixels. */
const MIN_PANE_WIDTH = 300;

/** Default max viewport width for clamping (used when window is unavailable). */
const DEFAULT_MAX_VIEWPORT = 1440;

// ---------------------------------------------------------------------------
// Phase 8 types
// ---------------------------------------------------------------------------

/** Editing state machine: VIEWING -> EDITING -> SAVING -> VIEWING. */
export type EditingState = "viewing" | "editing" | "saving";

/** Version metadata for the version timeline. */
export interface VersionInfo {
  /** Version identifier (prefixed string, e.g. `ver_...`). */
  version_id: string;
  /** Monotonic version number (1, 2, 3, ...). */
  version_number: number;
  /** Who created this version: `"agent"` or `"user"`. */
  created_by: string;
  /** ISO 8601 timestamp. */
  created_at: string;
  /** Optional description of what changed. */
  description: string | null;
  /** User-assigned name (null = auto "vN"). */
  name: string | null;
}

/** A single diff hunk returned by the backend. */
export interface DiffHunkInfo {
  /** Operation type. */
  op: "insert" | "delete" | "equal";
  /** Starting line in the old version. */
  old_start: number;
  /** Number of lines in the old version. */
  old_count: number;
  /** Starting line in the new version. */
  new_start: number;
  /** Number of lines in the new version. */
  new_count: number;
  /** Hunk content. */
  content: string;
}

/** Per-hunk decision in a diff review. */
export type HunkDecision = "accepted" | "rejected" | "pending";

/** Diff review state for an artifact. */
export interface DiffState {
  /** Whether diff mode is currently active. */
  active: boolean;
  /** Source version ID (left side). */
  fromVersionId: string | null;
  /** Target version ID (right side). */
  toVersionId: string | null;
  /** Diff hunks from the backend. */
  hunks: DiffHunkInfo[];
  /** Per-hunk accept/reject decisions keyed by hunk index. */
  hunkDecisions: Record<number, HunkDecision>;
}

// ---------------------------------------------------------------------------
// Tab type
// ---------------------------------------------------------------------------

/** A single artifact tab in the pane. */
export interface ArtifactTab {
  /** Artifact identifier (prefixed string, e.g. `art_...`). */
  artifactId: string;
  /** Renderer kind name (e.g. `"code"`, `"markdown"`). */
  kind: string;
  /** Human-readable title. */
  title: string;
  /** Current version identifier (prefixed string, e.g. `ver_...`). */
  versionId: string;
  /** Full content of the artifact. `null` while loading. */
  content: string | null;
  /** Content size in bytes. */
  contentSize: number;
  /** Display mode: rendered preview or raw source code. */
  previewMode: "preview" | "code";
}

// ---------------------------------------------------------------------------
// Store interface
// ---------------------------------------------------------------------------

/** Shape of the artifact store state and actions. */
interface ArtifactStoreState {
  // --- Tab state ---

  /** Ordered list of open artifact tabs. */
  tabs: ArtifactTab[];
  /** Currently active tab's artifact ID (null = no tab selected). */
  activeTabId: string | null;
  /** Whether the artifact pane is visible. */
  paneVisible: boolean;
  /** Pane width in pixels. */
  paneWidth: number;

  // --- Phase 8: per-artifact state Maps ---

  /** Editing state machine per artifact. */
  editingStates: Map<string, EditingState>;
  /** Unsaved content per artifact (null = no unsaved changes). */
  unsavedContent: Map<string, string | null>;
  /** Edit error messages per artifact. */
  editErrors: Map<string, string | null>;
  /** Version history per artifact. */
  versionHistories: Map<string, VersionInfo[]>;
  /** Currently selected version per artifact. */
  activeVersionIds: Map<string, string>;
  /** Second version selected for compare per artifact. */
  compareVersionIds: Map<string, string | null>;
  /** Diff review state per artifact. */
  diffStates: Map<string, DiffState>;
  /** Last known clean version per artifact. */
  lastCleanVersionIds: Map<string, string | null>;
  /** Runtime errors per artifact. */
  runtimeErrors: Map<string, string | null>;

  // --- Computed selectors ---

  /** First 6 tabs (visible in the tab bar). */
  visibleTabs: () => ArtifactTab[];
  /** Tabs beyond the 6th (shown in overflow menu). */
  overflowTabs: () => ArtifactTab[];
  /** The currently active tab, or null. */
  activeTab: () => ArtifactTab | null;

  // --- Phase 8: getters ---

  /** Get editing state for an artifact (defaults to "viewing"). */
  getEditingState: (artifactId: string) => EditingState;
  /** Get unsaved content for an artifact (null if none). */
  getUnsavedContent: (artifactId: string) => string | null;
  /** Get edit error for an artifact (null if none). */
  getEditError: (artifactId: string) => string | null;
  /** Get version history for an artifact (empty array if none). */
  getVersionHistory: (artifactId: string) => VersionInfo[];
  /** Get active version ID for an artifact (null if none). */
  getActiveVersionId: (artifactId: string) => string | null;
  /** Get compare version ID for an artifact (null if none). */
  getCompareVersionId: (artifactId: string) => string | null;
  /** Get diff state for an artifact. */
  getDiffState: (artifactId: string) => DiffState;
  /** Get last clean version ID for an artifact (null if none). */
  getLastCleanVersion: (artifactId: string) => string | null;
  /** Get runtime error for an artifact (null if none). */
  getRuntimeError: (artifactId: string) => string | null;

  // --- Tab actions ---

  /**
   * Open a tab for an artifact. If the artifact is already open, switches to it.
   * Sets the artifact as the active tab.
   */
  openTab: (artifact: {
    artifactId: string;
    kind: string;
    title: string;
    versionId: string;
  }) => void;

  /** Close a tab by artifact ID. Activates the previous tab (or clears if last). */
  closeTab: (artifactId: string) => void;

  /** Switch the active tab to the given artifact ID. */
  switchTab: (artifactId: string) => void;

  /** Reorder tabs by moving a tab from one index to another. */
  reorderTabs: (fromIndex: number, toIndex: number) => void;

  /** Set the content and size for an artifact tab. */
  setContent: (artifactId: string, content: string, contentSize: number) => void;

  /** Show or hide the artifact pane. */
  setPaneVisible: (visible: boolean) => void;

  /** Set pane width, clamped to [300, viewportWidth - 300]. */
  setPaneWidth: (width: number) => void;

  /** Set preview mode (preview or code) for a specific artifact. */
  setPreviewMode: (artifactId: string, mode: "preview" | "code") => void;

  // --- Phase 8: editing state machine actions ---

  /** Transition artifact to "editing" state. */
  startEditing: (artifactId: string) => void;
  /**
   * Submit an edit for saving (transitions to "saving").
   * UI should call commands.artifactUpdate after this.
   */
  saveEdit: (artifactId: string, content: string) => void;
  /** Mark save as complete (transitions to "viewing", updates versionId). */
  saveEditComplete: (artifactId: string, versionId: string, versionNumber: number) => void;
  /** Mark save as failed (transitions back to "editing", stores error). */
  saveEditError: (artifactId: string, error: string) => void;
  /** Cancel editing (transitions to "viewing", clears unsaved content). */
  cancelEditing: (artifactId: string) => void;
  /** Set unsaved content for an artifact being edited. */
  setUnsavedContent: (artifactId: string, content: string) => void;

  // --- Phase 8: version history actions ---

  /**
   * Set version history for an artifact.
   * UI should call commands.artifactVersions to populate this.
   */
  setVersionHistory: (artifactId: string, versions: VersionInfo[]) => void;
  /** Select a version as the active version for viewing. */
  selectVersion: (artifactId: string, versionId: string) => void;
  /** Assign a user-friendly name to a version. */
  nameVersion: (artifactId: string, versionId: string, name: string) => void;

  // --- Phase 8: diff state actions ---

  /**
   * Enter diff mode for an artifact.
   * UI should call commands.artifactDiff after this to fetch hunks.
   */
  enterDiffMode: (artifactId: string, fromVersionId: string, toVersionId: string) => void;
  /** Set diff hunks (after backend returns them). */
  setDiffHunks: (artifactId: string, hunks: DiffHunkInfo[]) => void;
  /** Accept a specific hunk by index. */
  acceptHunk: (artifactId: string, hunkIndex: number) => void;
  /** Reject a specific hunk by index. */
  rejectHunk: (artifactId: string, hunkIndex: number) => void;
  /** Accept all hunks in the current diff. */
  acceptAllHunks: (artifactId: string) => void;
  /** Reject all hunks in the current diff. */
  rejectAllHunks: (artifactId: string) => void;
  /** Exit diff mode. */
  exitDiffMode: (artifactId: string) => void;

  // --- Phase 8: two-version compare ---

  /** Toggle a second version for compare (Cmd+click). */
  toggleCompareVersion: (artifactId: string, versionId: string) => void;

  // --- Phase 8: error recovery actions ---

  /** Set the last known clean version for error recovery. */
  setLastCleanVersion: (artifactId: string, versionId: string) => void;
  /** Set a runtime error for an artifact. */
  setRuntimeError: (artifactId: string, error: string) => void;
  /** Clear runtime error for an artifact. */
  clearRuntimeError: (artifactId: string) => void;

  // --- Event handlers (called from use-event-stream) ---

  /** Handle ArtifactCreated event: open tab, show pane, fetch content. */
  handleArtifactCreated: (event: {
    artifact_id: string;
    kind: string;
    title: string;
    version_id: string;
  }) => void;

  /** Handle ArtifactUpdated event: update version, re-fetch content. */
  handleArtifactUpdated: (event: {
    artifact_id: string;
    version_id: string;
  }) => void;

  // --- Lifecycle ---

  /** Reset all state to defaults. */
  reset: () => void;
}

/** Get the effective max width for clamping. */
function getMaxWidth(): number {
  if (typeof window !== "undefined" && window.innerWidth > 0) {
    return window.innerWidth;
  }
  return DEFAULT_MAX_VIEWPORT;
}

/** Clamp width to valid range. */
function clampWidth(width: number): number {
  const maxWidth = getMaxWidth() - MIN_PANE_WIDTH;
  return Math.max(MIN_PANE_WIDTH, Math.min(width, maxWidth));
}

/**
 * Fire-and-forget content fetch for an artifact.
 * Calls commands.artifactGet and updates the store on success.
 */
function fetchArtifactContent(artifactId: string): void {
  import("../ipc/bindings")
    .then(({ commands }) => commands.artifactGet(artifactId))
    .then((result) => {
      if (result.status === "ok") {
        const data = result.data;
        useArtifactStore
          .getState()
          .setContent(artifactId, data.content, data.content.length);
      }
    })
    .catch(() => {
      // Fire-and-forget: log but don't crash on fetch failure.
      // The tab will remain with content: null (loading state).
    });
}

/** Default diff state for an artifact not in diff mode. */
const DEFAULT_DIFF_STATE: DiffState = {
  active: false,
  fromVersionId: null,
  toVersionId: null,
  hunks: [],
  hunkDecisions: {},
};

const initialState = {
  tabs: [] as ArtifactTab[],
  activeTabId: null as string | null,
  paneVisible: false,
  paneWidth: DEFAULT_PANE_WIDTH,
  // Phase 8 Maps
  editingStates: new Map<string, EditingState>(),
  unsavedContent: new Map<string, string | null>(),
  editErrors: new Map<string, string | null>(),
  versionHistories: new Map<string, VersionInfo[]>(),
  activeVersionIds: new Map<string, string>(),
  compareVersionIds: new Map<string, string | null>(),
  diffStates: new Map<string, DiffState>(),
  lastCleanVersionIds: new Map<string, string | null>(),
  runtimeErrors: new Map<string, string | null>(),
};

/**
 * Clean up all Phase 8 per-artifact state from Maps.
 * Returns new Map instances to trigger Zustand re-render.
 */
function cleanupArtifactState(
  state: typeof initialState,
  artifactId: string,
): Partial<typeof initialState> {
  const editingStates = new Map(state.editingStates);
  editingStates.delete(artifactId);

  const unsavedContent = new Map(state.unsavedContent);
  unsavedContent.delete(artifactId);

  const editErrors = new Map(state.editErrors);
  editErrors.delete(artifactId);

  const versionHistories = new Map(state.versionHistories);
  versionHistories.delete(artifactId);

  const activeVersionIds = new Map(state.activeVersionIds);
  activeVersionIds.delete(artifactId);

  const compareVersionIds = new Map(state.compareVersionIds);
  compareVersionIds.delete(artifactId);

  const diffStates = new Map(state.diffStates);
  diffStates.delete(artifactId);

  const lastCleanVersionIds = new Map(state.lastCleanVersionIds);
  lastCleanVersionIds.delete(artifactId);

  const runtimeErrors = new Map(state.runtimeErrors);
  runtimeErrors.delete(artifactId);

  return {
    editingStates,
    unsavedContent,
    editErrors,
    versionHistories,
    activeVersionIds,
    compareVersionIds,
    diffStates,
    lastCleanVersionIds,
    runtimeErrors,
  };
}

export const useArtifactStore = create<ArtifactStoreState>()((set, get) => ({
  ...initialState,

  // --- Computed selectors ---

  visibleTabs() {
    return get().tabs.slice(0, MAX_VISIBLE_TABS);
  },

  overflowTabs() {
    return get().tabs.slice(MAX_VISIBLE_TABS);
  },

  activeTab() {
    const { tabs, activeTabId } = get();
    if (activeTabId === null) return null;
    return tabs.find((t) => t.artifactId === activeTabId) ?? null;
  },

  // --- Phase 8: getters ---

  getEditingState(artifactId) {
    return get().editingStates.get(artifactId) ?? "viewing";
  },

  getUnsavedContent(artifactId) {
    return get().unsavedContent.get(artifactId) ?? null;
  },

  getEditError(artifactId) {
    return get().editErrors.get(artifactId) ?? null;
  },

  getVersionHistory(artifactId) {
    return get().versionHistories.get(artifactId) ?? [];
  },

  getActiveVersionId(artifactId) {
    return get().activeVersionIds.get(artifactId) ?? null;
  },

  getCompareVersionId(artifactId) {
    return get().compareVersionIds.get(artifactId) ?? null;
  },

  getDiffState(artifactId) {
    return get().diffStates.get(artifactId) ?? { ...DEFAULT_DIFF_STATE };
  },

  getLastCleanVersion(artifactId) {
    return get().lastCleanVersionIds.get(artifactId) ?? null;
  },

  getRuntimeError(artifactId) {
    return get().runtimeErrors.get(artifactId) ?? null;
  },

  // --- Tab actions ---

  openTab(artifact) {
    set((state) => {
      // If artifact already open, just switch to it
      const existing = state.tabs.find(
        (t) => t.artifactId === artifact.artifactId,
      );
      if (existing) {
        return { activeTabId: artifact.artifactId };
      }

      // Create new tab
      const newTab: ArtifactTab = {
        artifactId: artifact.artifactId,
        kind: artifact.kind,
        title: artifact.title,
        versionId: artifact.versionId,
        content: null,
        contentSize: 0,
        previewMode: "preview",
      };

      return {
        tabs: [...state.tabs, newTab],
        activeTabId: artifact.artifactId,
      };
    });
  },

  closeTab(artifactId) {
    set((state) => {
      const idx = state.tabs.findIndex((t) => t.artifactId === artifactId);
      if (idx === -1) return state;

      const newTabs = state.tabs.filter((t) => t.artifactId !== artifactId);

      // Determine new active tab
      let newActiveTabId = state.activeTabId;
      if (state.activeTabId === artifactId) {
        if (newTabs.length === 0) {
          newActiveTabId = null;
        } else {
          // Activate previous tab (index - 1), or first tab if closing index 0
          const prevIdx = Math.max(0, idx - 1);
          newActiveTabId = newTabs[prevIdx]?.artifactId ?? null;
        }
      }

      // Clean up all Phase 8 per-artifact state
      const cleanup = cleanupArtifactState(state, artifactId);

      return {
        tabs: newTabs,
        activeTabId: newActiveTabId,
        ...cleanup,
      };
    });
  },

  switchTab(artifactId) {
    set({ activeTabId: artifactId });
  },

  reorderTabs(fromIndex, toIndex) {
    set((state) => {
      const tabs = [...state.tabs];
      if (
        fromIndex < 0 ||
        fromIndex >= tabs.length ||
        toIndex < 0 ||
        toIndex >= tabs.length
      ) {
        return state;
      }
      const [moved] = tabs.splice(fromIndex, 1);
      if (moved === undefined) return state;
      tabs.splice(toIndex, 0, moved);
      return { tabs };
    });
  },

  setContent(artifactId, content, contentSize) {
    set((state) => {
      const idx = state.tabs.findIndex((t) => t.artifactId === artifactId);
      if (idx === -1) return state;
      const existing = state.tabs[idx];
      if (existing === undefined) return state;
      const updated: ArtifactTab = { ...existing, content, contentSize };
      return {
        tabs: [
          ...state.tabs.slice(0, idx),
          updated,
          ...state.tabs.slice(idx + 1),
        ],
      };
    });
  },

  setPaneVisible(visible) {
    set({ paneVisible: visible });
  },

  setPaneWidth(width) {
    set({ paneWidth: clampWidth(width) });
  },

  setPreviewMode(artifactId, mode) {
    set((state) => {
      const idx = state.tabs.findIndex((t) => t.artifactId === artifactId);
      if (idx === -1) return state;
      const existing = state.tabs[idx];
      if (existing === undefined) return state;
      const updated: ArtifactTab = { ...existing, previewMode: mode };
      return {
        tabs: [
          ...state.tabs.slice(0, idx),
          updated,
          ...state.tabs.slice(idx + 1),
        ],
      };
    });
  },

  // --- Phase 8: editing state machine actions ---

  startEditing(artifactId) {
    set((state) => ({
      editingStates: new Map(state.editingStates).set(artifactId, "editing"),
    }));
  },

  saveEdit(artifactId, _content) {
    set((state) => ({
      editingStates: new Map(state.editingStates).set(artifactId, "saving"),
    }));
  },

  saveEditComplete(artifactId, versionId, _versionNumber) {
    set((state) => {
      // Update editing state to viewing
      const editingStates = new Map(state.editingStates).set(artifactId, "viewing");

      // Clear unsaved content and edit errors
      const unsavedContent = new Map(state.unsavedContent);
      unsavedContent.delete(artifactId);
      const editErrors = new Map(state.editErrors);
      editErrors.delete(artifactId);

      // Update tab versionId
      const idx = state.tabs.findIndex((t) => t.artifactId === artifactId);
      if (idx === -1) {
        return { editingStates, unsavedContent, editErrors };
      }
      const existing = state.tabs[idx];
      if (existing === undefined) {
        return { editingStates, unsavedContent, editErrors };
      }
      const updated: ArtifactTab = { ...existing, versionId };
      return {
        tabs: [
          ...state.tabs.slice(0, idx),
          updated,
          ...state.tabs.slice(idx + 1),
        ],
        editingStates,
        unsavedContent,
        editErrors,
      };
    });
  },

  saveEditError(artifactId, error) {
    set((state) => ({
      editingStates: new Map(state.editingStates).set(artifactId, "editing"),
      editErrors: new Map(state.editErrors).set(artifactId, error),
    }));
  },

  cancelEditing(artifactId) {
    set((state) => {
      const editingStates = new Map(state.editingStates).set(artifactId, "viewing");
      const unsavedContent = new Map(state.unsavedContent);
      unsavedContent.delete(artifactId);
      const editErrors = new Map(state.editErrors);
      editErrors.delete(artifactId);
      return { editingStates, unsavedContent, editErrors };
    });
  },

  setUnsavedContent(artifactId, content) {
    set((state) => ({
      unsavedContent: new Map(state.unsavedContent).set(artifactId, content),
    }));
  },

  // --- Phase 8: version history actions ---

  setVersionHistory(artifactId, versions) {
    set((state) => {
      const versionHistories = new Map(state.versionHistories).set(artifactId, versions);
      // Default active version to the latest (highest version_number)
      const latest = versions.reduce<VersionInfo | null>((max, v) => {
        if (max === null || v.version_number > max.version_number) return v;
        return max;
      }, null);
      const activeVersionIds = new Map(state.activeVersionIds);
      if (latest) {
        activeVersionIds.set(artifactId, latest.version_id);
      }
      return { versionHistories, activeVersionIds };
    });
  },

  selectVersion(artifactId, versionId) {
    set((state) => ({
      activeVersionIds: new Map(state.activeVersionIds).set(artifactId, versionId),
    }));
  },

  nameVersion(artifactId, versionId, name) {
    set((state) => {
      const history = state.versionHistories.get(artifactId);
      if (!history) return state;
      const updated = history.map((v) =>
        v.version_id === versionId ? { ...v, name } : v,
      );
      return {
        versionHistories: new Map(state.versionHistories).set(artifactId, updated),
      };
    });
  },

  // --- Phase 8: diff state actions ---

  enterDiffMode(artifactId, fromVersionId, toVersionId) {
    set((state) => ({
      diffStates: new Map(state.diffStates).set(artifactId, {
        active: true,
        fromVersionId,
        toVersionId,
        hunks: [],
        hunkDecisions: {},
      }),
    }));
  },

  setDiffHunks(artifactId, hunks) {
    set((state) => {
      const existing = state.diffStates.get(artifactId);
      if (!existing) return state;
      return {
        diffStates: new Map(state.diffStates).set(artifactId, {
          ...existing,
          hunks,
        }),
      };
    });
  },

  acceptHunk(artifactId, hunkIndex) {
    set((state) => {
      const existing = state.diffStates.get(artifactId);
      if (!existing) return state;
      return {
        diffStates: new Map(state.diffStates).set(artifactId, {
          ...existing,
          hunkDecisions: { ...existing.hunkDecisions, [hunkIndex]: "accepted" },
        }),
      };
    });
  },

  rejectHunk(artifactId, hunkIndex) {
    set((state) => {
      const existing = state.diffStates.get(artifactId);
      if (!existing) return state;
      return {
        diffStates: new Map(state.diffStates).set(artifactId, {
          ...existing,
          hunkDecisions: { ...existing.hunkDecisions, [hunkIndex]: "rejected" },
        }),
      };
    });
  },

  acceptAllHunks(artifactId) {
    set((state) => {
      const existing = state.diffStates.get(artifactId);
      if (!existing) return state;
      const decisions: Record<number, HunkDecision> = {};
      for (let i = 0; i < existing.hunks.length; i++) {
        decisions[i] = "accepted";
      }
      return {
        diffStates: new Map(state.diffStates).set(artifactId, {
          ...existing,
          hunkDecisions: decisions,
        }),
      };
    });
  },

  rejectAllHunks(artifactId) {
    set((state) => {
      const existing = state.diffStates.get(artifactId);
      if (!existing) return state;
      const decisions: Record<number, HunkDecision> = {};
      for (let i = 0; i < existing.hunks.length; i++) {
        decisions[i] = "rejected";
      }
      return {
        diffStates: new Map(state.diffStates).set(artifactId, {
          ...existing,
          hunkDecisions: decisions,
        }),
      };
    });
  },

  exitDiffMode(artifactId) {
    set((state) => {
      const existing = state.diffStates.get(artifactId);
      if (!existing) return state;
      return {
        diffStates: new Map(state.diffStates).set(artifactId, {
          ...existing,
          active: false,
        }),
      };
    });
  },

  // --- Phase 8: two-version compare ---

  toggleCompareVersion(artifactId, versionId) {
    set((state) => {
      const current = state.compareVersionIds.get(artifactId) ?? null;
      const next = current === versionId ? null : versionId;
      return {
        compareVersionIds: new Map(state.compareVersionIds).set(artifactId, next),
      };
    });
  },

  // --- Phase 8: error recovery actions ---

  setLastCleanVersion(artifactId, versionId) {
    set((state) => ({
      lastCleanVersionIds: new Map(state.lastCleanVersionIds).set(artifactId, versionId),
    }));
  },

  setRuntimeError(artifactId, error) {
    set((state) => ({
      runtimeErrors: new Map(state.runtimeErrors).set(artifactId, error),
    }));
  },

  clearRuntimeError(artifactId) {
    set((state) => {
      const runtimeErrors = new Map(state.runtimeErrors);
      runtimeErrors.delete(artifactId);
      return { runtimeErrors };
    });
  },

  // --- Event handlers ---

  handleArtifactCreated(event) {
    get().openTab({
      artifactId: event.artifact_id,
      kind: event.kind,
      title: event.title,
      versionId: event.version_id,
    });
    set({ paneVisible: true });
    // Fire-and-forget content fetch
    fetchArtifactContent(event.artifact_id);
  },

  handleArtifactUpdated(event) {
    const { tabs } = get();
    const existing = tabs.find((t) => t.artifactId === event.artifact_id);
    if (!existing) return;

    // Update versionId
    set((state) => {
      const idx = state.tabs.findIndex(
        (t) => t.artifactId === event.artifact_id,
      );
      if (idx === -1) return state;
      const tab = state.tabs[idx];
      if (tab === undefined) return state;
      const updated: ArtifactTab = { ...tab, versionId: event.version_id };
      return {
        tabs: [
          ...state.tabs.slice(0, idx),
          updated,
          ...state.tabs.slice(idx + 1),
        ],
      };
    });

    // Fire-and-forget content refresh
    fetchArtifactContent(event.artifact_id);
  },

  // --- Lifecycle ---

  reset() {
    set({
      ...initialState,
      tabs: [],
      // Fresh Maps to avoid cross-test contamination
      editingStates: new Map(),
      unsavedContent: new Map(),
      editErrors: new Map(),
      versionHistories: new Map(),
      activeVersionIds: new Map(),
      compareVersionIds: new Map(),
      diffStates: new Map(),
      lastCleanVersionIds: new Map(),
      runtimeErrors: new Map(),
    });
  },
}));
