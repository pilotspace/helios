/**
 * RED gate tests for ProjectPicker component.
 *
 * 8 tests covering render, interactions, and keyboard behavior.
 * Uses @testing-library/react + vitest mocks for IPC and dialog.
 */
import { describe, it, expect, beforeEach, vi, type Mock } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import userEvent from "@testing-library/user-event";

// Mock Tauri dialog plugin
vi.mock("@tauri-apps/plugin-dialog", () => ({
  open: vi.fn(),
}));

// Mock IPC bindings
vi.mock("@/ipc/bindings", () => ({
  commands: {
    projectOpen: vi.fn(),
    projectCreateWorkspace: vi.fn(),
    projectCreateScratch: vi.fn(),
    projectListRecents: vi.fn(),
    projectPinRecent: vi.fn(),
    projectUnpinRecent: vi.fn(),
    projectRemoveRecent: vi.fn(),
  },
}));

// Mock workspace store — provide a controllable store
const mockOpenProject = vi.fn();
const mockCreateWorkspace = vi.fn();
const mockCreateScratch = vi.fn();
const mockLoadRecents = vi.fn();
const mockPinRecent = vi.fn();
const mockUnpinRecent = vi.fn();
const mockRemoveRecent = vi.fn();
const mockRecents: Array<{
  path: string;
  name: string;
  pinned: boolean;
  last_opened: number;
}> = [];

vi.mock("@/stores/workspace-store", () => ({
  useWorkspaceStore: vi.fn((selector: (state: Record<string, unknown>) => unknown) => {
    const state = {
      currentProject: null,
      recents: mockRecents,
      isLoading: false,
      error: null,
      isProjectOpen: false,
      openProject: mockOpenProject,
      createWorkspace: mockCreateWorkspace,
      createScratch: mockCreateScratch,
      loadRecents: mockLoadRecents,
      pinRecent: mockPinRecent,
      unpinRecent: mockUnpinRecent,
      removeRecent: mockRemoveRecent,
    };
    return selector(state);
  }),
}));

import { ProjectPicker } from "../ProjectPicker";
import { open as tauriOpen } from "@tauri-apps/plugin-dialog";

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("ProjectPicker", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    mockRecents.length = 0;
  });

  // Test 1: Renders three sections
  it("renders Open, Create, and Recent sections", () => {
    render(<ProjectPicker />);

    expect(screen.getByText(/open folder/i)).toBeInTheDocument();
    expect(screen.getByText(/create new/i)).toBeInTheDocument();
    expect(screen.getByText("Recent Projects")).toBeInTheDocument();
  });

  // Test 2: Open button triggers Tauri dialog
  it("Open Folder button calls Tauri dialog", async () => {
    const user = userEvent.setup();
    (tauriOpen as Mock).mockResolvedValue("/selected/path");
    mockOpenProject.mockResolvedValue(undefined);

    render(<ProjectPicker />);

    const openBtn = screen.getByRole("button", { name: /open folder/i });
    await user.click(openBtn);

    expect(tauriOpen).toHaveBeenCalledWith(
      expect.objectContaining({ directory: true }),
    );
  });

  // Test 3: Create validates name (empty name)
  it("Create form shows validation error for empty name", async () => {
    const user = userEvent.setup();
    render(<ProjectPicker />);

    // Click "Create New" to expand the form
    const createBtn = screen.getByRole("button", { name: /create new/i });
    await user.click(createBtn);

    // Try to submit with empty name
    const submitBtn = screen.getByRole("button", { name: /create$/i });
    await user.click(submitBtn);

    expect(screen.getByText(/name is required/i)).toBeInTheDocument();
  });

  // Test 4: Recents list renders items
  it("renders recent projects list when recents exist", () => {
    mockRecents.push(
      { path: "/projects/alpha", name: "Alpha", pinned: false, last_opened: Date.now() },
      { path: "/projects/beta", name: "Beta", pinned: true, last_opened: Date.now() - 3600000 },
    );

    render(<ProjectPicker />);

    expect(screen.getByText("Alpha")).toBeInTheDocument();
    expect(screen.getByText("Beta")).toBeInTheDocument();
  });

  // Test 5: Clicking a recent project opens it
  it("clicking a recent project calls openProject", async () => {
    const user = userEvent.setup();
    mockRecents.push(
      { path: "/projects/alpha", name: "Alpha", pinned: false, last_opened: Date.now() },
    );
    mockOpenProject.mockResolvedValue(undefined);

    render(<ProjectPicker />);

    const recentItem = screen.getByText("Alpha");
    await user.click(recentItem);

    expect(mockOpenProject).toHaveBeenCalledWith("/projects/alpha");
  });

  // Test 6: Pin toggle on recent item
  it("pin button toggles pin state on a recent", async () => {
    mockRecents.push(
      { path: "/projects/alpha", name: "Alpha", pinned: false, last_opened: Date.now() },
    );

    render(<ProjectPicker />);

    // Pin button only appears on hover — fire mouseEnter to trigger state update
    const recentItem = screen.getByText("Alpha").closest("[role='listitem']")!;
    fireEvent.mouseEnter(recentItem);

    const pinBtn = screen.getByRole("button", { name: /pin/i });
    fireEvent.click(pinBtn);

    expect(mockPinRecent).toHaveBeenCalledWith("/projects/alpha");
  });

  // Test 7: Scratch button calls createScratch
  it("Scratch button calls createScratch", async () => {
    const user = userEvent.setup();
    mockCreateScratch.mockResolvedValue(undefined);

    render(<ProjectPicker />);

    const scratchBtn = screen.getByRole("button", { name: /scratch/i });
    await user.click(scratchBtn);

    expect(mockCreateScratch).toHaveBeenCalled();
  });

  // Test 8: Escape does not dismiss (project required)
  it("Escape keypress does not dismiss the picker", async () => {
    const user = userEvent.setup();
    render(<ProjectPicker />);

    await user.keyboard("{Escape}");

    // Picker should still be rendered
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });
});
