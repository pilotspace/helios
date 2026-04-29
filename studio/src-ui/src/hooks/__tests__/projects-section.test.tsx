/**
 * TDD tests for ProjectsSection UI component.
 *
 * Plan 12-07, Task 2 tests:
 * - Test 7: projects_section_renders_project_list
 * - Test 8: projects_section_delete_dialog_requires_name_match
 *
 * Uses @testing-library/react + vitest mocks for Zustand store.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import type { Project } from "../../ipc/bindings";

// ---------------------------------------------------------------------------
// Mocks
// ---------------------------------------------------------------------------

// Mock Tauri APIs
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(), emit: vi.fn() }));

// Mock IPC bindings
vi.mock("../../ipc/bindings", () => ({
  commands: {
    projectList: vi.fn(),
    projectCreate: vi.fn(),
    projectRename: vi.fn(),
    projectArchive: vi.fn(),
    projectDelete: vi.fn(),
  },
}));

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

// Mock the project store with controllable state
const mockLoadProjects = vi.fn();
const mockDeleteProject = vi.fn();

let storeState = {
  projects: [] as Project[],
  isLoading: false,
  error: null as string | null,
  loadProjects: mockLoadProjects,
  createProject: vi.fn(),
  renameProject: vi.fn(),
  archiveProject: vi.fn(),
  deleteProject: mockDeleteProject,
};

vi.mock("../../stores/project-store", () => ({
  useProjectStore: (selector?: (s: typeof storeState) => unknown) =>
    selector ? selector(storeState) : storeState,
}));

// ---------------------------------------------------------------------------
// Lazy import after mocks
// ---------------------------------------------------------------------------
const { ProjectsSection } = await import(
  "../../components/settings/ProjectsSection"
);

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("ProjectsSection", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    storeState = {
      projects: [],
      isLoading: false,
      error: null,
      loadProjects: mockLoadProjects,
      createProject: vi.fn(),
      renameProject: vi.fn(),
      archiveProject: vi.fn(),
      deleteProject: mockDeleteProject,
    };
  });

  // Test 7: renders project list with names visible
  it("renders project list with all project names visible", () => {
    const p1 = makeProject({ name: "Alpha Project" });
    const p2 = makeProject({ name: "Beta Project" });
    storeState.projects = [p1, p2];

    render(<ProjectsSection />);

    expect(screen.getByText("Alpha Project")).toBeDefined();
    expect(screen.getByText("Beta Project")).toBeDefined();
  });

  // Test 8: delete dialog requires name match to enable button
  it("delete dialog requires exact name match before enabling delete button", async () => {
    const project = makeProject({ name: "My Important Project" });
    storeState.projects = [project];

    render(<ProjectsSection />);

    // Click the delete icon button
    const deleteButton = screen.getByLabelText(`Delete project ${project.name}`);
    fireEvent.click(deleteButton);

    // Dialog should appear with disabled "Delete Project" button
    const confirmButton = screen.getByRole("button", { name: /Delete Project/i });
    expect(confirmButton).toHaveProperty("disabled", true);

    // Type wrong name
    const input = screen.getByPlaceholderText(/Type "My Important Project" to confirm/i);
    fireEvent.change(input, { target: { value: "wrong name" } });
    expect(confirmButton).toHaveProperty("disabled", true);

    // Type correct name
    fireEvent.change(input, { target: { value: "My Important Project" } });
    expect(confirmButton).toHaveProperty("disabled", false);
  });
});
