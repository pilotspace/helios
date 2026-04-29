/**
 * RED gate tests for useWorkspaceStore.
 *
 * Exercises workspace open/create/recents lifecycle backed by IPC commands.
 * Uses vitest mock for IPC commands and Tauri dialog — no real backend needed.
 */
import { describe, it, expect, beforeEach, vi, type Mock } from "vitest";

// Mock bindings before importing store
vi.mock("../../ipc/bindings", () => ({
  commands: {
    projectOpen: vi.fn(),
    projectCreateWorkspace: vi.fn(),
    projectCreateScratch: vi.fn(),
    projectListRecents: vi.fn(),
    projectPinRecent: vi.fn(),
    projectUnpinRecent: vi.fn(),
    projectRemoveRecent: vi.fn(),
    projectReadLocalSetting: vi.fn().mockResolvedValue({ status: "ok", data: null }),
    projectWriteLocalSetting: vi.fn().mockResolvedValue({ status: "ok", data: null }),
  },
}));

import { useWorkspaceStore } from "../workspace-store";
import { commands } from "../../ipc/bindings";

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("useWorkspaceStore", () => {
  beforeEach(() => {
    useWorkspaceStore.setState({
      currentProject: null,
      recents: [],
      isLoading: false,
      error: null,
      sidebarMode: "agent",
    });
    vi.clearAllMocks();
  });

  it("openProject sets currentProject from IPC result", async () => {
    (commands.projectOpen as Mock).mockResolvedValue({
      status: "ok",
      data: { path: "/home/user/my-project", name: "my-project", has_helios: true, helios_md_exists: false },
    });

    await useWorkspaceStore.getState().openProject("/home/user/my-project");

    const state = useWorkspaceStore.getState();
    expect(state.currentProject).not.toBeNull();
    expect(state.currentProject?.name).toBe("my-project");
    expect(state.currentProject?.path).toBe("/home/user/my-project");
    // isProjectOpen is a JS getter — verify via non-null currentProject
    expect(state.currentProject !== null).toBe(true);
  });

  it("createWorkspace sets currentProject after IPC create", async () => {
    (commands.projectCreateWorkspace as Mock).mockResolvedValue({
      status: "ok",
      data: { path: "/tmp/parent/new-ws", name: "new-ws", has_helios: false, helios_md_exists: false },
    });

    await useWorkspaceStore.getState().createWorkspace("/tmp/parent", "new-ws");

    const state = useWorkspaceStore.getState();
    expect(state.currentProject?.name).toBe("new-ws");
  });

  it("createScratch sets currentProject from timestamped workspace", async () => {
    (commands.projectCreateScratch as Mock).mockResolvedValue({
      status: "ok",
      data: { path: "/home/user/Documents/Helios/scratch/20260429", name: "20260429", has_helios: false, helios_md_exists: false },
    });

    await useWorkspaceStore.getState().createScratch();

    const state = useWorkspaceStore.getState();
    expect(state.currentProject).not.toBeNull();
    expect(state.currentProject?.path).toContain("scratch");
  });

  it("loadRecents populates recents from IPC", async () => {
    const recents = [
      { path: "/a", name: "Project A", pinned: true, last_opened: Date.now() },
      { path: "/b", name: "Project B", pinned: false, last_opened: Date.now() - 60000 },
    ];
    (commands.projectListRecents as Mock).mockResolvedValue({
      status: "ok",
      data: recents,
    });

    await useWorkspaceStore.getState().loadRecents();

    const state = useWorkspaceStore.getState();
    expect(state.recents).toHaveLength(2);
    expect(state.recents[0]?.name).toBe("Project A");
    expect(state.recents[0]?.pinned).toBe(true);
  });

  it("pinRecent calls IPC and reloads recents", async () => {
    (commands.projectPinRecent as Mock).mockResolvedValue({ status: "ok", data: null });
    (commands.projectListRecents as Mock).mockResolvedValue({
      status: "ok",
      data: [{ path: "/a", name: "A", pinned: true, last_opened: Date.now() }],
    });

    await useWorkspaceStore.getState().pinRecent("/a");

    expect(commands.projectPinRecent).toHaveBeenCalledWith("/a");
    expect(commands.projectListRecents).toHaveBeenCalled();
  });

  it("currentProject is null when no project is set", () => {
    expect(useWorkspaceStore.getState().currentProject).toBeNull();
  });

  it("sets error state on IPC failure", async () => {
    (commands.projectOpen as Mock).mockResolvedValue({
      status: "error",
      error: "Path does not exist",
    });

    await useWorkspaceStore.getState().openProject("/nonexistent");

    const state = useWorkspaceStore.getState();
    expect(state.error).toBe("Path does not exist");
    expect(state.currentProject).toBeNull();
  });
});
