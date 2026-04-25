/**
 * RED/GREEN gate tests for VersionTimeline logic (08-04 Task 1 TDD).
 *
 * Tests the pure helper functions exported from VersionTimeline.tsx:
 * - shouldShowHistoryButton: determines if History strip toggle should render
 * - shouldShowCompareButton: determines if Compare button should render
 *
 * Also tests the version tab interaction logic via the artifact store
 * (selectVersion, toggleCompareVersion, nameVersion) to verify the
 * full data flow that VersionTimeline consumes.
 *
 * These are non-React tests -- no @testing-library.
 * RED gate: fails until VersionTimeline.tsx exists and exports helpers.
 * GREEN gate: passes once implementation is complete.
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import type { VersionInfo } from "../../../stores/artifact-store";

// Mock IPC bindings
vi.mock("../../../ipc/bindings", () => ({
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
    artifactVersions: vi.fn().mockResolvedValue({ status: "ok", data: [] }),
    artifactGetVersion: vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_1",
        kind: "code",
        title: "test",
        content: "hello",
        version_id: "ver_1",
        version_number: 1,
        created_by: "agent",
      },
    }),
  },
}));

import { useArtifactStore } from "../../../stores/artifact-store";

// Import helpers (will fail at RED gate -- module doesn't exist yet)
import {
  shouldShowHistoryButton,
  shouldShowCompareButton,
} from "../VersionTimeline";

// ---------------------------------------------------------------------------
// Test data
// ---------------------------------------------------------------------------

function makeVersion(n: number, overrides?: Partial<VersionInfo>): VersionInfo {
  return {
    version_id: `ver_${n}`,
    version_number: n,
    created_by: "agent",
    created_at: `2026-04-25T10:0${n % 10}:00Z`,
    description: null,
    name: null,
    ...overrides,
  };
}

function resetStore() {
  useArtifactStore.getState().reset();
}

// ---------------------------------------------------------------------------
// shouldShowHistoryButton
// ---------------------------------------------------------------------------

describe("shouldShowHistoryButton", () => {
  it("returns false when 5 or fewer versions", () => {
    const versions = Array.from({ length: 5 }, (_, i) => makeVersion(i + 1));
    expect(shouldShowHistoryButton(versions)).toBe(false);
  });

  it("returns true when more than 5 versions", () => {
    const versions = Array.from({ length: 7 }, (_, i) => makeVersion(i + 1));
    expect(shouldShowHistoryButton(versions)).toBe(true);
  });

  it("returns false for empty array", () => {
    expect(shouldShowHistoryButton([])).toBe(false);
  });

  it("returns false for exactly 1 version", () => {
    expect(shouldShowHistoryButton([makeVersion(1)])).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// shouldShowCompareButton
// ---------------------------------------------------------------------------

describe("shouldShowCompareButton", () => {
  it("returns true when compareVersionId is non-null", () => {
    expect(shouldShowCompareButton("ver_1", "ver_2")).toBe(true);
  });

  it("returns false when compareVersionId is null", () => {
    expect(shouldShowCompareButton("ver_1", null)).toBe(false);
  });

  it("returns false when both are null", () => {
    expect(shouldShowCompareButton(null, null)).toBe(false);
  });
});

// ---------------------------------------------------------------------------
// Store integration: selectVersion + toggleCompare flow
// ---------------------------------------------------------------------------

describe("version selection flow via store", () => {
  beforeEach(() => {
    resetStore();
  });

  it("selectVersion updates the active version for an artifact", () => {
    const store = useArtifactStore.getState();
    store.setVersionHistory("art_1", [makeVersion(1), makeVersion(2)]);
    // After setVersionHistory, activeVersionId should be the latest (v2)
    expect(store.getActiveVersionId("art_1")).toBe("ver_2");

    store.selectVersion("art_1", "ver_1");
    expect(useArtifactStore.getState().getActiveVersionId("art_1")).toBe(
      "ver_1",
    );
  });

  it("toggleCompareVersion sets and clears compare version", () => {
    const store = useArtifactStore.getState();
    // Set compare to ver_1
    store.toggleCompareVersion("art_1", "ver_1");
    expect(useArtifactStore.getState().getCompareVersionId("art_1")).toBe(
      "ver_1",
    );

    // Toggle same version off
    store.toggleCompareVersion("art_1", "ver_1");
    expect(useArtifactStore.getState().getCompareVersionId("art_1")).toBeNull();
  });

  it("Cmd+click selects second version -- two-selection state", () => {
    const store = useArtifactStore.getState();
    store.setVersionHistory("art_1", [makeVersion(1), makeVersion(2), makeVersion(3)]);

    // Active is ver_3 (latest)
    expect(store.getActiveVersionId("art_1")).toBe("ver_3");

    // Cmd+click on ver_1
    store.toggleCompareVersion("art_1", "ver_1");
    const afterToggle = useArtifactStore.getState();
    expect(afterToggle.getActiveVersionId("art_1")).toBe("ver_3");
    expect(afterToggle.getCompareVersionId("art_1")).toBe("ver_1");

    // Both are non-null -> Compare button should show
    expect(
      shouldShowCompareButton(
        afterToggle.getActiveVersionId("art_1"),
        afterToggle.getCompareVersionId("art_1"),
      ),
    ).toBe(true);
  });

  it("render with 3 versions: shouldShowHistoryButton is false", () => {
    const versions = [makeVersion(1), makeVersion(2), makeVersion(3)];
    useArtifactStore.getState().setVersionHistory("art_1", versions);
    expect(shouldShowHistoryButton(versions)).toBe(false);
  });

  it("render with 7 versions: shouldShowHistoryButton is true", () => {
    const versions = Array.from({ length: 7 }, (_, i) => makeVersion(i + 1));
    useArtifactStore.getState().setVersionHistory("art_1", versions);
    expect(shouldShowHistoryButton(versions)).toBe(true);
  });

  it("nameVersion updates version name in store", () => {
    const store = useArtifactStore.getState();
    store.setVersionHistory("art_1", [makeVersion(1), makeVersion(2)]);

    store.nameVersion("art_1", "ver_1", "Initial save");
    const history = useArtifactStore.getState().getVersionHistory("art_1");
    const v1 = history.find((v) => v.version_id === "ver_1");
    expect(v1?.name).toBe("Initial save");
  });
});
