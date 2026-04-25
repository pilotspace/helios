/**
 * TDD tests for artifact store editing extensions (Plan 08-02).
 *
 * RED phase: 24 tests covering editing state machine, version history,
 * diff state, two-version compare, and error recovery.
 * All state is pure Zustand -- no IPC calls in the store.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";

// Mock IPC bindings -- prevents jsdom crash from @tauri-apps/api/core import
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

/** Helper: open a tab and return its artifactId. */
function openTestTab(
  artifactId = "art_001",
  opts?: { content?: string; versionId?: string },
) {
  const store = useArtifactStore.getState();
  store.openTab({
    artifactId,
    kind: "code",
    title: "Test File",
    versionId: opts?.versionId ?? "ver_001",
  });
  if (opts?.content !== undefined) {
    store.setContent(artifactId, opts.content, opts.content.length);
  }
  return artifactId;
}

/** Sample version history for tests. */
function sampleVersions() {
  return [
    {
      version_id: "ver_001",
      version_number: 1,
      created_by: "agent",
      created_at: "2026-04-01T00:00:00Z",
      description: "Initial",
      name: null,
    },
    {
      version_id: "ver_002",
      version_number: 2,
      created_by: "user",
      created_at: "2026-04-02T00:00:00Z",
      description: "Edit",
      name: null,
    },
    {
      version_id: "ver_003",
      version_number: 3,
      created_by: "agent",
      created_at: "2026-04-03T00:00:00Z",
      description: "Refactor",
      name: null,
    },
  ];
}

/** Sample diff hunks for tests. */
function sampleHunks() {
  return [
    {
      op: "delete" as const,
      old_start: 1,
      old_count: 2,
      new_start: 1,
      new_count: 0,
      content: "old line",
    },
    {
      op: "insert" as const,
      old_start: 3,
      old_count: 0,
      new_start: 1,
      new_count: 2,
      content: "new line",
    },
    {
      op: "equal" as const,
      old_start: 5,
      old_count: 1,
      new_start: 3,
      new_count: 1,
      content: "unchanged",
    },
  ];
}

describe("Artifact Store — Editing State Machine", () => {
  beforeEach(() => {
    useArtifactStore.getState().reset();
    vi.clearAllMocks();
  });

  // -- Editing State Machine --

  it("1. initial editing state is viewing", () => {
    const id = openTestTab();
    expect(useArtifactStore.getState().getEditingState(id)).toBe("viewing");
  });

  it("2. startEditing transitions to editing", () => {
    const id = openTestTab();
    useArtifactStore.getState().startEditing(id);
    expect(useArtifactStore.getState().getEditingState(id)).toBe("editing");
  });

  it("3. saveEdit transitions to saving", () => {
    const id = openTestTab();
    useArtifactStore.getState().startEditing(id);
    useArtifactStore.getState().saveEdit(id, "new content");
    expect(useArtifactStore.getState().getEditingState(id)).toBe("saving");
  });

  it("4. saveEditComplete transitions to viewing and updates versionId", () => {
    const id = openTestTab();
    useArtifactStore.getState().startEditing(id);
    useArtifactStore.getState().saveEdit(id, "new content");
    useArtifactStore.getState().saveEditComplete(id, "ver_new", 2);
    expect(useArtifactStore.getState().getEditingState(id)).toBe("viewing");
    const tab = useArtifactStore.getState().tabs.find(
      (t) => t.artifactId === id,
    );
    expect(tab?.versionId).toBe("ver_new");
  });

  it("5. saveEditError transitions back to editing with error", () => {
    const id = openTestTab();
    useArtifactStore.getState().startEditing(id);
    useArtifactStore.getState().saveEdit(id, "new content");
    useArtifactStore.getState().saveEditError(id, "connection error");
    expect(useArtifactStore.getState().getEditingState(id)).toBe("editing");
    expect(useArtifactStore.getState().getEditError(id)).toBe(
      "connection error",
    );
  });

  it("6. cancelEditing transitions to viewing", () => {
    const id = openTestTab();
    useArtifactStore.getState().startEditing(id);
    useArtifactStore.getState().cancelEditing(id);
    expect(useArtifactStore.getState().getEditingState(id)).toBe("viewing");
  });

  it("7. unsaved content tracked and cleared on cancel", () => {
    const id = openTestTab("art_001", { content: "original" });
    useArtifactStore.getState().startEditing(id);
    useArtifactStore.getState().setUnsavedContent(id, "modified");
    expect(useArtifactStore.getState().getUnsavedContent(id)).toBe("modified");
    useArtifactStore.getState().cancelEditing(id);
    expect(useArtifactStore.getState().getUnsavedContent(id)).toBeNull();
  });
});

describe("Artifact Store — Version History", () => {
  beforeEach(() => {
    useArtifactStore.getState().reset();
    vi.clearAllMocks();
  });

  it("8. setVersionHistory stores and retrieves version history", () => {
    const id = openTestTab();
    const versions = sampleVersions();
    useArtifactStore.getState().setVersionHistory(id, versions);
    expect(useArtifactStore.getState().getVersionHistory(id)).toEqual(versions);
  });

  it("9. active version defaults to latest (highest version_number)", () => {
    const id = openTestTab();
    useArtifactStore.getState().setVersionHistory(id, sampleVersions());
    expect(useArtifactStore.getState().getActiveVersionId(id)).toBe("ver_003");
  });

  it("10. selectVersion changes active version", () => {
    const id = openTestTab();
    useArtifactStore.getState().setVersionHistory(id, sampleVersions());
    useArtifactStore.getState().selectVersion(id, "ver_001");
    expect(useArtifactStore.getState().getActiveVersionId(id)).toBe("ver_001");
  });

  it("11. nameVersion sets a user-assigned name on a version", () => {
    const id = openTestTab();
    useArtifactStore.getState().setVersionHistory(id, sampleVersions());
    useArtifactStore.getState().nameVersion(id, "ver_002", "Release 1");
    const history = useArtifactStore.getState().getVersionHistory(id);
    const v2 = history.find((v) => v.version_id === "ver_002");
    expect(v2?.name).toBe("Release 1");
  });
});

describe("Artifact Store — Diff State", () => {
  beforeEach(() => {
    useArtifactStore.getState().reset();
    vi.clearAllMocks();
  });

  it("12. enterDiffMode initializes diff state", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff).toEqual({
      active: true,
      fromVersionId: "ver_001",
      toVersionId: "ver_003",
      hunks: [],
      hunkDecisions: {},
    });
  });

  it("13. setDiffHunks populates hunks", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    useArtifactStore.getState().setDiffHunks(id, sampleHunks());
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff.hunks).toHaveLength(3);
  });

  it("14. acceptHunk marks hunk as accepted", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    useArtifactStore.getState().setDiffHunks(id, sampleHunks());
    useArtifactStore.getState().acceptHunk(id, 1);
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff.hunkDecisions[1]).toBe("accepted");
  });

  it("15. rejectHunk marks hunk as rejected", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    useArtifactStore.getState().setDiffHunks(id, sampleHunks());
    useArtifactStore.getState().rejectHunk(id, 0);
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff.hunkDecisions[0]).toBe("rejected");
  });

  it("16. acceptAllHunks marks all hunks as accepted", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    useArtifactStore.getState().setDiffHunks(id, sampleHunks());
    useArtifactStore.getState().acceptAllHunks(id);
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff.hunkDecisions[0]).toBe("accepted");
    expect(diff.hunkDecisions[1]).toBe("accepted");
    expect(diff.hunkDecisions[2]).toBe("accepted");
  });

  it("17. rejectAllHunks marks all hunks as rejected", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    useArtifactStore.getState().setDiffHunks(id, sampleHunks());
    useArtifactStore.getState().rejectAllHunks(id);
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff.hunkDecisions[0]).toBe("rejected");
    expect(diff.hunkDecisions[1]).toBe("rejected");
    expect(diff.hunkDecisions[2]).toBe("rejected");
  });

  it("18. exitDiffMode deactivates diff", () => {
    const id = openTestTab();
    useArtifactStore.getState().enterDiffMode(id, "ver_001", "ver_003");
    useArtifactStore.getState().setDiffHunks(id, sampleHunks());
    useArtifactStore.getState().acceptHunk(id, 0);
    useArtifactStore.getState().exitDiffMode(id);
    const diff = useArtifactStore.getState().getDiffState(id);
    expect(diff.active).toBe(false);
  });
});

describe("Artifact Store — Two-Version Compare", () => {
  beforeEach(() => {
    useArtifactStore.getState().reset();
    vi.clearAllMocks();
  });

  it("19. toggleCompareVersion selects a second version for compare", () => {
    const id = openTestTab();
    useArtifactStore.getState().setVersionHistory(id, sampleVersions());
    useArtifactStore.getState().selectVersion(id, "ver_003");
    useArtifactStore.getState().toggleCompareVersion(id, "ver_001");
    expect(useArtifactStore.getState().getCompareVersionId(id)).toBe(
      "ver_001",
    );
  });

  it("20. toggleCompareVersion deselects when toggling same version", () => {
    const id = openTestTab();
    useArtifactStore.getState().setVersionHistory(id, sampleVersions());
    useArtifactStore.getState().toggleCompareVersion(id, "ver_001");
    useArtifactStore.getState().toggleCompareVersion(id, "ver_001");
    expect(useArtifactStore.getState().getCompareVersionId(id)).toBeNull();
  });
});

describe("Artifact Store — Error Recovery", () => {
  beforeEach(() => {
    useArtifactStore.getState().reset();
    vi.clearAllMocks();
  });

  it("21. setLastCleanVersion stores last clean version id", () => {
    const id = openTestTab();
    useArtifactStore.getState().setLastCleanVersion(id, "ver_002");
    expect(useArtifactStore.getState().getLastCleanVersion(id)).toBe(
      "ver_002",
    );
  });

  it("22. setRuntimeError stores runtime error message", () => {
    const id = openTestTab();
    useArtifactStore
      .getState()
      .setRuntimeError(id, "TypeError: x is not a function");
    expect(useArtifactStore.getState().getRuntimeError(id)).toBe(
      "TypeError: x is not a function",
    );
  });

  it("23. clearRuntimeError clears runtime error", () => {
    const id = openTestTab();
    useArtifactStore
      .getState()
      .setRuntimeError(id, "TypeError: x is not a function");
    useArtifactStore.getState().clearRuntimeError(id);
    expect(useArtifactStore.getState().getRuntimeError(id)).toBeNull();
  });

  it("24. closeTab clears all Phase 8 state (no memory leak)", () => {
    const id = openTestTab("art_leak");
    const store = useArtifactStore.getState();

    // Set up all Phase 8 state
    store.startEditing(id);
    store.setUnsavedContent(id, "modified");
    store.setVersionHistory(id, sampleVersions());
    store.enterDiffMode(id, "ver_001", "ver_003");
    store.setDiffHunks(id, sampleHunks());
    store.setLastCleanVersion(id, "ver_001");
    store.setRuntimeError(id, "some error");
    store.toggleCompareVersion(id, "ver_001");

    // Close the tab
    useArtifactStore.getState().closeTab(id);

    // Verify all state maps are cleaned up
    const s = useArtifactStore.getState();
    expect(s.getEditingState(id)).toBe("viewing"); // default (not found)
    expect(s.getUnsavedContent(id)).toBeNull();
    expect(s.getEditError(id)).toBeNull();
    expect(s.getVersionHistory(id)).toEqual([]);
    expect(s.getActiveVersionId(id)).toBeNull();
    expect(s.getCompareVersionId(id)).toBeNull();
    expect(s.getDiffState(id).active).toBe(false);
    expect(s.getLastCleanVersion(id)).toBeNull();
    expect(s.getRuntimeError(id)).toBeNull();
  });
});
