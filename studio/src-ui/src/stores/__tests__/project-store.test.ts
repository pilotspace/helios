/**
 * RED gate tests for useProjectStore.
 *
 * All assertions here MUST fail before store implementation exists.
 * Tests exercise behavioral invariants for project CRUD operations.
 *
 * Uses vitest mock for IPC commands — no real Tauri backend required.
 */
import { describe, it, expect, beforeEach, vi, type Mock } from "vitest";

// Mock bindings before importing store
vi.mock("../../ipc/bindings", () => ({
  commands: {
    projectList: vi.fn(),
    projectCreate: vi.fn(),
    projectRename: vi.fn(),
    projectArchive: vi.fn(),
    projectDelete: vi.fn(),
  },
}));

import { useProjectStore } from "../project-store";
import { commands } from "../../ipc/bindings";
import type { Project } from "../../ipc/bindings";

/** Helper to create a Project with sensible defaults. */
function makeProject(overrides: Partial<Project> = {}): Project {
  return {
    id: crypto.randomUUID(),
    name: "Test Project",
    description: null,
    instructions: null,
    knowledge_paths: [],
    status: "Active",
    created_at: Date.now(),
    last_used_at: null,
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// Store tests
// ---------------------------------------------------------------------------

describe("useProjectStore", () => {
  beforeEach(() => {
    // Reset store to clean state between tests
    useProjectStore.setState({
      projects: [],
      isLoading: false,
      error: null,
    });
    vi.clearAllMocks();
  });

  // Test 1: loadProjects populates projects from IPC
  it("loadProjects populates store with projects from backend", async () => {
    const p1 = makeProject({ name: "Project A" });
    const p2 = makeProject({ name: "Project B" });

    (commands.projectList as Mock).mockResolvedValue({
      status: "ok",
      data: [p1, p2],
    });

    await useProjectStore.getState().loadProjects();

    const state = useProjectStore.getState();
    expect(state.projects).toHaveLength(2);
    expect(state.projects[0]?.name).toBe("Project A");
    expect(state.projects[1]?.name).toBe("Project B");
    expect(state.isLoading).toBe(false);
  });

  // Test 2: createProject adds new project to store
  it("createProject adds project returned by IPC to store", async () => {
    const newProject = makeProject({ name: "New Project" });

    (commands.projectCreate as Mock).mockResolvedValue({
      status: "ok",
      data: newProject,
    });

    await useProjectStore.getState().createProject("New Project");

    const state = useProjectStore.getState();
    expect(state.projects).toHaveLength(1);
    expect(state.projects[0]?.name).toBe("New Project");
    expect(state.projects[0]?.id).toBe(newProject.id);
  });

  // Test 3: renameProject updates the project name in store
  it("renameProject updates name of matching project", async () => {
    const project = makeProject({ name: "Old Name" });
    useProjectStore.setState({ projects: [project] });

    const renamed = { ...project, name: "New Name" };
    (commands.projectRename as Mock).mockResolvedValue({
      status: "ok",
      data: renamed,
    });

    await useProjectStore.getState().renameProject(project.id, "New Name");

    const state = useProjectStore.getState();
    expect(state.projects[0]?.name).toBe("New Name");
  });

  // Test 4: archiveProject updates status to Archived
  it("archiveProject sets project status to Archived", async () => {
    const project = makeProject({ name: "To Archive", status: "Active" });
    useProjectStore.setState({ projects: [project] });

    const archived = { ...project, status: "Archived" as const };
    (commands.projectArchive as Mock).mockResolvedValue({
      status: "ok",
      data: archived,
    });

    await useProjectStore.getState().archiveProject(project.id);

    const state = useProjectStore.getState();
    expect(state.projects[0]?.status).toBe("Archived");
  });

  // Test 5: deleteProject removes project from store
  it("deleteProject removes project from store list", async () => {
    const project = makeProject({ name: "To Delete" });
    useProjectStore.setState({ projects: [project] });

    (commands.projectDelete as Mock).mockResolvedValue({
      status: "ok",
      data: null,
    });

    await useProjectStore.getState().deleteProject(project.id, "To Delete");

    const state = useProjectStore.getState();
    expect(state.projects).toHaveLength(0);
  });

  // Test 6: error state is set when IPC fails
  it("sets error state when IPC command fails", async () => {
    (commands.projectCreate as Mock).mockResolvedValue({
      status: "error",
      error: "Backend validation failed",
    });

    await useProjectStore.getState().createProject("Bad Project");

    const state = useProjectStore.getState();
    expect(state.error).toBe("Backend validation failed");
    expect(state.projects).toHaveLength(0);
  });
});
