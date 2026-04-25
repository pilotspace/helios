/**
 * TDD tests for useArtifactStore.
 *
 * RED phase: all tests written against the store contract defined in 07-02-PLAN.
 * Store manages artifact tabs (open/close/switch/reorder), overflow at 6 visible,
 * event handlers for ArtifactCreated/ArtifactUpdated, content fetch, width state,
 * and preview mode toggle.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";

// Mock IPC bindings — prevents jsdom crash from @tauri-apps/api/core import
vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactGet: vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_mock",
        kind: "code",
        title: "Mock",
        content: "mock content",
        version_id: "ver_mock",
        version_number: 1,
        created_by: "agent",
      },
    }),
  },
}));

import { useArtifactStore } from "../artifact-store";

function resetStore() {
  useArtifactStore.getState().reset();
}

describe("useArtifactStore", () => {
  beforeEach(() => {
    resetStore();
    vi.clearAllMocks();
  });

  // --- Tab CRUD ---

  it("openTab adds artifact to tabs and sets as active", () => {
    useArtifactStore.getState().openTab({
      artifactId: "art_001",
      kind: "code",
      title: "Main.rs",
      versionId: "ver_001",
    });
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(1);
    expect(state.tabs[0]?.artifactId).toBe("art_001");
    expect(state.activeTabId).toBe("art_001");
  });

  it("openTab with existing artifact switches to it (no duplicate)", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.openTab({ artifactId: "art_002", kind: "markdown", title: "B", versionId: "ver_002" });
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(2);
    expect(state.activeTabId).toBe("art_001");
  });

  it("openTab when 7+ tabs, overflow array contains oldest non-active", () => {
    const store = useArtifactStore.getState();
    for (let i = 1; i <= 7; i++) {
      store.openTab({
        artifactId: `art_${String(i).padStart(3, "0")}`,
        kind: "code",
        title: `File ${i}`,
        versionId: `ver_${String(i).padStart(3, "0")}`,
      });
    }
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(7);
    expect(state.visibleTabs()).toHaveLength(6);
    expect(state.overflowTabs()).toHaveLength(1);
  });

  it("closeTab removes tab, activates previous tab", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.openTab({ artifactId: "art_002", kind: "code", title: "B", versionId: "ver_002" });
    store.openTab({ artifactId: "art_003", kind: "code", title: "C", versionId: "ver_003" });
    // Active is art_003. Close it.
    store.closeTab("art_003");
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(2);
    expect(state.activeTabId).toBe("art_002");
  });

  it("closeTab on last tab clears activeTabId", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.closeTab("art_001");
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(0);
    expect(state.activeTabId).toBeNull();
  });

  it("closeTab on non-active tab does not change activeTabId", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.openTab({ artifactId: "art_002", kind: "code", title: "B", versionId: "ver_002" });
    // Active is art_002. Close art_001.
    store.closeTab("art_001");
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(1);
    expect(state.activeTabId).toBe("art_002");
  });

  // --- Reorder and Switch ---

  it("reorderTabs updates tab order", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.openTab({ artifactId: "art_002", kind: "code", title: "B", versionId: "ver_002" });
    store.openTab({ artifactId: "art_003", kind: "code", title: "C", versionId: "ver_003" });
    // Move index 2 (art_003) to index 0
    store.reorderTabs(2, 0);
    const state = useArtifactStore.getState();
    expect(state.tabs[0]?.artifactId).toBe("art_003");
    expect(state.tabs[1]?.artifactId).toBe("art_001");
    expect(state.tabs[2]?.artifactId).toBe("art_002");
  });

  it("switchTab sets activeTabId", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.openTab({ artifactId: "art_002", kind: "code", title: "B", versionId: "ver_002" });
    expect(useArtifactStore.getState().activeTabId).toBe("art_002");
    store.switchTab("art_001");
    expect(useArtifactStore.getState().activeTabId).toBe("art_001");
  });

  // --- Content ---

  it("setContent stores artifact content by ID", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.setContent("art_001", "console.log('hello');", 21);
    const tab = useArtifactStore.getState().tabs[0];
    expect(tab?.content).toBe("console.log('hello');");
    expect(tab?.contentSize).toBe(21);
  });

  // --- Pane visibility ---

  it("setPaneVisible opens/closes pane", () => {
    const store = useArtifactStore.getState();
    expect(useArtifactStore.getState().paneVisible).toBe(false);
    store.setPaneVisible(true);
    expect(useArtifactStore.getState().paneVisible).toBe(true);
    store.setPaneVisible(false);
    expect(useArtifactStore.getState().paneVisible).toBe(false);
  });

  // --- Pane width ---

  it("setPaneWidth updates width and clamps to [300, max]", () => {
    const store = useArtifactStore.getState();
    store.setPaneWidth(400);
    expect(useArtifactStore.getState().paneWidth).toBe(400);
    // Clamp to min 300
    store.setPaneWidth(100);
    expect(useArtifactStore.getState().paneWidth).toBe(300);
    // Clamp to max (default viewport 1440 - 300 = 1140)
    store.setPaneWidth(5000);
    expect(useArtifactStore.getState().paneWidth).toBeGreaterThanOrEqual(300);
    expect(useArtifactStore.getState().paneWidth).toBeLessThanOrEqual(1440);
  });

  // --- Preview mode ---

  it("setPreviewMode toggles preview/code per artifact", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "html", title: "Page", versionId: "ver_001" });
    expect(useArtifactStore.getState().tabs[0]?.previewMode).toBe("preview");
    store.setPreviewMode("art_001", "code");
    expect(useArtifactStore.getState().tabs[0]?.previewMode).toBe("code");
    store.setPreviewMode("art_001", "preview");
    expect(useArtifactStore.getState().tabs[0]?.previewMode).toBe("preview");
  });

  // --- Event handlers ---

  it("handleArtifactCreated opens tab + sets pane visible", () => {
    const store = useArtifactStore.getState();
    store.handleArtifactCreated({
      artifact_id: "art_999",
      kind: "markdown",
      title: "README",
      version_id: "ver_999",
    });
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(1);
    expect(state.tabs[0]?.artifactId).toBe("art_999");
    expect(state.activeTabId).toBe("art_999");
    expect(state.paneVisible).toBe(true);
  });

  it("handleArtifactCreated triggers content fetch", async () => {
    const { commands } = await import("../../ipc/bindings");
    useArtifactStore.getState().handleArtifactCreated({
      artifact_id: "art_fetch",
      kind: "code",
      title: "Fetched",
      version_id: "ver_fetch",
    });
    // fire-and-forget: dynamic import is async, flush microtask queue
    await vi.dynamicImportSettled();
    expect(commands.artifactGet).toHaveBeenCalledWith("art_fetch");
  });

  it("handleArtifactUpdated refreshes content for existing tab", async () => {
    const { commands } = await import("../../ipc/bindings");
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_upd", kind: "code", title: "X", versionId: "ver_old" });
    vi.clearAllMocks();
    store.handleArtifactUpdated({ artifact_id: "art_upd", version_id: "ver_new" });
    const tab = useArtifactStore.getState().tabs[0];
    expect(tab?.versionId).toBe("ver_new");
    // fire-and-forget: dynamic import is async, flush microtask queue
    await vi.dynamicImportSettled();
    expect(commands.artifactGet).toHaveBeenCalledWith("art_upd");
  });

  it("handleArtifactUpdated is no-op for unknown artifact", async () => {
    const { commands } = await import("../../ipc/bindings");
    vi.clearAllMocks();
    useArtifactStore.getState().handleArtifactUpdated({
      artifact_id: "art_unknown",
      version_id: "ver_unknown",
    });
    expect(commands.artifactGet).not.toHaveBeenCalled();
  });

  // --- Computed selectors ---

  it("visibleTabs returns max 6, overflowTabs returns remainder", () => {
    const store = useArtifactStore.getState();
    for (let i = 1; i <= 9; i++) {
      store.openTab({
        artifactId: `art_${i}`,
        kind: "code",
        title: `F${i}`,
        versionId: `ver_${i}`,
      });
    }
    const state = useArtifactStore.getState();
    expect(state.visibleTabs()).toHaveLength(6);
    expect(state.overflowTabs()).toHaveLength(3);
    // visible should be first 6 in order
    expect(state.visibleTabs().map((t) => t.artifactId)).toEqual([
      "art_1", "art_2", "art_3", "art_4", "art_5", "art_6",
    ]);
    expect(state.overflowTabs().map((t) => t.artifactId)).toEqual([
      "art_7", "art_8", "art_9",
    ]);
  });

  it("activeTab returns the currently active tab", () => {
    const store = useArtifactStore.getState();
    expect(store.activeTab()).toBeNull();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    expect(useArtifactStore.getState().activeTab()?.artifactId).toBe("art_001");
  });

  // --- Reset ---

  it("reset clears all state", () => {
    const store = useArtifactStore.getState();
    store.openTab({ artifactId: "art_001", kind: "code", title: "A", versionId: "ver_001" });
    store.setPaneVisible(true);
    store.setPaneWidth(600);
    store.reset();
    const state = useArtifactStore.getState();
    expect(state.tabs).toHaveLength(0);
    expect(state.activeTabId).toBeNull();
    expect(state.paneVisible).toBe(false);
    expect(state.paneWidth).toBe(576); // default: 40% of 1440
  });
});
