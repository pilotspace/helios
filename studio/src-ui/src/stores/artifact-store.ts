/**
 * Zustand store for artifact tab management.
 *
 * Manages the artifact pane's tab state: open/close/switch/reorder tabs,
 * max 6 visible with overflow, content fetching from backend, pane
 * visibility and width, and preview mode per artifact.
 *
 * Event handlers (handleArtifactCreated, handleArtifactUpdated) are called
 * from use-event-stream.ts when IPC events arrive from the Tauri backend.
 *
 * Width persistence helpers (loadPersistedWidth, persistWidth) are provided
 * for the UI pane component (Plan 07-03) to call — not auto-called here.
 *
 * Cross-store access: none. This store is self-contained.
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

  // --- Computed selectors ---

  /** First 6 tabs (visible in the tab bar). */
  visibleTabs: () => ArtifactTab[];
  /** Tabs beyond the 6th (shown in overflow menu). */
  overflowTabs: () => ArtifactTab[];
  /** The currently active tab, or null. */
  activeTab: () => ArtifactTab | null;

  // --- Actions ---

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

const initialState = {
  tabs: [] as ArtifactTab[],
  activeTabId: null as string | null,
  paneVisible: false,
  paneWidth: DEFAULT_PANE_WIDTH,
};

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

  // --- Actions ---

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

      return {
        tabs: newTabs,
        activeTabId: newActiveTabId,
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
    set({ ...initialState, tabs: [] });
  },
}));
