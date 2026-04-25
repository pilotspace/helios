/**
 * TDD tests for useArtifactEditing hook (Plan 08-03 Task 1).
 *
 * Tests the editing lifecycle: autosave, Cmd+S, Escape, IPC error handling.
 * Since the hook uses React hooks internally, we test the extracted logic
 * by mocking the store and IPC bindings and testing through Zustand directly.
 *
 * RED phase: all tests fail until use-artifact-editing.ts is implemented.
 * GREEN phase: all tests pass.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// ---------------------------------------------------------------------------
// Mock @tauri-apps/api/core -- jsdom has no Tauri runtime
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Mock IPC bindings -- intercept artifactUpdate calls
// ---------------------------------------------------------------------------
const mockArtifactUpdate = vi.fn();
vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactGet: vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_001",
        kind: "code",
        title: "Test",
        content: "test content",
        version_id: "ver_001",
        version_number: 1,
        created_by: "agent",
      },
    }),
    artifactUpdate: (...args: unknown[]) => mockArtifactUpdate(...args),
  },
}));

import { useArtifactStore } from "../../stores/artifact-store";
import {
  createEditingController,
  type EditingController,
} from "../use-artifact-editing";

/** Helper: open a tab in the store. */
function openTestTab(artifactId = "art_001") {
  const store = useArtifactStore.getState();
  store.openTab({
    artifactId,
    kind: "code",
    title: "Test File",
    versionId: "ver_001",
  });
  store.setContent(artifactId, "original content", "original content".length);
  return artifactId;
}

describe("useArtifactEditing / createEditingController", () => {
  let controller: EditingController;

  beforeEach(() => {
    vi.useFakeTimers();
    useArtifactStore.getState().reset();
    openTestTab("art_001");
    controller = createEditingController("art_001");
    mockArtifactUpdate.mockReset();
  });

  afterEach(() => {
    controller.cleanup();
    vi.useRealTimers();
  });

  // -------------------------------------------------------------------------
  // Autosave timer
  // -------------------------------------------------------------------------

  it("fires autosave after 2000ms of inactivity", async () => {
    mockArtifactUpdate.mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_001",
        version_id: "ver_002",
        version_number: 2,
        created_by: "user",
      },
    });

    // Enter editing mode
    useArtifactStore.getState().startEditing("art_001");

    // Simulate content change
    controller.handleContentChange("new content");

    // State should be editing with unsaved content
    expect(useArtifactStore.getState().getUnsavedContent("art_001")).toBe(
      "new content",
    );

    // Advance to just before autosave threshold
    vi.advanceTimersByTime(1999);
    expect(mockArtifactUpdate).not.toHaveBeenCalled();

    // Advance past threshold
    vi.advanceTimersByTime(1);

    // Autosave should have been triggered -- flush promise
    await vi.runOnlyPendingTimersAsync();

    expect(mockArtifactUpdate).toHaveBeenCalledWith(
      "art_001",
      "new content",
      "user",
      null,
    );
  });

  it("resets autosave timer on each content change", async () => {
    mockArtifactUpdate.mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_001",
        version_id: "ver_002",
        version_number: 2,
        created_by: "user",
      },
    });

    useArtifactStore.getState().startEditing("art_001");

    // First content change
    controller.handleContentChange("first");
    vi.advanceTimersByTime(1500);

    // Second content change resets timer
    controller.handleContentChange("second");
    vi.advanceTimersByTime(1500);

    // Should not have saved yet (only 1500ms since last change)
    expect(mockArtifactUpdate).not.toHaveBeenCalled();

    // Advance the remaining 500ms
    vi.advanceTimersByTime(500);
    await vi.runOnlyPendingTimersAsync();

    // Now it should save with the latest content
    expect(mockArtifactUpdate).toHaveBeenCalledWith(
      "art_001",
      "second",
      "user",
      null,
    );
  });

  // -------------------------------------------------------------------------
  // Cmd+S immediate save
  // -------------------------------------------------------------------------

  it("handleSave triggers immediate save via IPC", async () => {
    mockArtifactUpdate.mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_001",
        version_id: "ver_003",
        version_number: 3,
        created_by: "user",
      },
    });

    useArtifactStore.getState().startEditing("art_001");
    controller.handleContentChange("cmd-s content");

    // Immediate save
    await controller.handleSave();

    expect(mockArtifactUpdate).toHaveBeenCalledWith(
      "art_001",
      "cmd-s content",
      "user",
      null,
    );

    // Verify store was updated with saveEditComplete
    const state = useArtifactStore.getState();
    expect(state.getEditingState("art_001")).toBe("viewing");
  });

  // -------------------------------------------------------------------------
  // Escape cancels editing
  // -------------------------------------------------------------------------

  it("handleCancel calls cancelEditing and clears unsaved content", () => {
    useArtifactStore.getState().startEditing("art_001");
    controller.handleContentChange("unsaved stuff");

    expect(useArtifactStore.getState().getEditingState("art_001")).toBe(
      "editing",
    );
    expect(useArtifactStore.getState().getUnsavedContent("art_001")).toBe(
      "unsaved stuff",
    );

    controller.handleCancel();

    expect(useArtifactStore.getState().getEditingState("art_001")).toBe(
      "viewing",
    );
    expect(useArtifactStore.getState().getUnsavedContent("art_001")).toBeNull();
  });

  // -------------------------------------------------------------------------
  // Cleanup clears timer
  // -------------------------------------------------------------------------

  it("cleanup clears pending autosave timer", () => {
    useArtifactStore.getState().startEditing("art_001");
    controller.handleContentChange("something");

    // Cleanup before autosave fires
    controller.cleanup();

    // Advance past autosave delay
    vi.advanceTimersByTime(3000);

    // Should NOT have called IPC
    expect(mockArtifactUpdate).not.toHaveBeenCalled();
  });

  // -------------------------------------------------------------------------
  // IPC error handling
  // -------------------------------------------------------------------------

  it("IPC error triggers saveEditError on the store", async () => {
    mockArtifactUpdate.mockResolvedValue({
      status: "error",
      error: "Network failure",
    });

    useArtifactStore.getState().startEditing("art_001");
    controller.handleContentChange("will fail");

    await controller.handleSave();

    const state = useArtifactStore.getState();
    // Should transition back to editing (not viewing) on error
    expect(state.getEditingState("art_001")).toBe("editing");
    expect(state.getEditError("art_001")).toBe("Network failure");
  });

  it("IPC rejection triggers saveEditError on the store", async () => {
    mockArtifactUpdate.mockRejectedValue(new Error("Connection refused"));

    useArtifactStore.getState().startEditing("art_001");
    controller.handleContentChange("will reject");

    await controller.handleSave();

    const state = useArtifactStore.getState();
    expect(state.getEditingState("art_001")).toBe("editing");
    expect(state.getEditError("art_001")).toBe("Connection refused");
  });

  // -------------------------------------------------------------------------
  // Reentry guard: autosave does not fire during "saving" state
  // -------------------------------------------------------------------------

  it("autosave does not fire when state is saving", async () => {
    mockArtifactUpdate.mockImplementation(
      () =>
        new Promise((resolve) =>
          setTimeout(
            () =>
              resolve({
                status: "ok",
                data: {
                  artifact_id: "art_001",
                  version_id: "ver_002",
                  version_number: 2,
                  created_by: "user",
                },
              }),
            5000,
          ),
        ),
    );

    useArtifactStore.getState().startEditing("art_001");
    controller.handleContentChange("saving content");

    // Manually trigger save (simulates Cmd+S) -- enters "saving" state
    const savePromise = controller.handleSave();

    // While save is in flight, make another content change
    controller.handleContentChange("more content");

    // Advance past autosave delay
    vi.advanceTimersByTime(2000);
    await vi.runOnlyPendingTimersAsync();

    // Only one IPC call should have been made (the manual one)
    expect(mockArtifactUpdate).toHaveBeenCalledTimes(1);

    // Complete the in-flight save
    vi.advanceTimersByTime(5000);
    await savePromise;
  });

  // -------------------------------------------------------------------------
  // handleSave with no unsaved content is a no-op
  // -------------------------------------------------------------------------

  it("handleSave with no unsaved content does nothing", async () => {
    useArtifactStore.getState().startEditing("art_001");

    await controller.handleSave();

    expect(mockArtifactUpdate).not.toHaveBeenCalled();
  });
});
