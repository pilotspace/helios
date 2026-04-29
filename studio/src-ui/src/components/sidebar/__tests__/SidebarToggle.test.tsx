/**
 * Tests for SidebarToggle + FileTreePanel + workspace-store sidebarMode.
 *
 * Phase 14a Task 7: sidebar toggle between Agent panel and File-tree panel.
 * 8 tests covering toggle rendering, state switching, keyboard shortcut,
 * persistence, and FileTreePanel placeholder behavior.
 */
import { describe, it, expect, beforeEach, vi, type Mock } from "vitest";
import { render, screen, fireEvent, act } from "@testing-library/react";

// ---------------------------------------------------------------------------
// Mock IPC bindings
// ---------------------------------------------------------------------------
vi.mock("../../../ipc/bindings", () => ({
  commands: {
    projectOpen: vi.fn(),
    projectCreateWorkspace: vi.fn(),
    projectCreateScratch: vi.fn(),
    projectListRecents: vi.fn(),
    projectPinRecent: vi.fn(),
    projectUnpinRecent: vi.fn(),
    projectRemoveRecent: vi.fn(),
    projectReadLocalSetting: vi.fn(),
    projectWriteLocalSetting: vi.fn(),
    projectReadHeliosMd: vi.fn(),
    projectWriteHeliosMd: vi.fn(),
  },
}));

// ---------------------------------------------------------------------------
// Mock tooltip (avoids Radix portal complexity in test env)
// ---------------------------------------------------------------------------
vi.mock("@/components/ui/tooltip", () => ({
  Tooltip: ({ children }: { children: React.ReactNode }) => <>{children}</>,
  TooltipTrigger: ({ children, asChild }: { children: React.ReactNode; asChild?: boolean }) => <>{asChild ? children : <span>{children}</span>}</>,
  TooltipContent: ({ children }: { children: React.ReactNode }) => <span data-testid="tooltip-content">{children}</span>,
  TooltipProvider: ({ children }: { children: React.ReactNode }) => <>{children}</>,
}));

import { SidebarToggle } from "../SidebarToggle";
import { FileTreePanel } from "../FileTreePanel";
import { useWorkspaceStore } from "../../../stores/workspace-store";
import { commands } from "../../../ipc/bindings";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function resetWorkspaceStore() {
  useWorkspaceStore.setState({
    currentProject: null,
    recents: [],
    isLoading: false,
    error: null,
    sidebarMode: "agent",
  });
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

describe("SidebarToggle", () => {
  beforeEach(() => {
    resetWorkspaceStore();
    vi.clearAllMocks();
  });

  // 1. test_sidebar_toggle_renders_two_options
  it("renders two toggle options (Agent and Files)", () => {
    render(<SidebarToggle mode="agent" onModeChange={vi.fn()} />);

    const tablist = screen.getByRole("tablist");
    expect(tablist).toBeDefined();

    const agentBtn = screen.getByTestId("sidebar-toggle-agent");
    const filesBtn = screen.getByTestId("sidebar-toggle-files");
    expect(agentBtn).toBeDefined();
    expect(filesBtn).toBeDefined();

    // Both have tab role
    expect(agentBtn.getAttribute("role")).toBe("tab");
    expect(filesBtn.getAttribute("role")).toBe("tab");
  });

  // 2. test_sidebar_toggle_default_agent
  it("defaults to Agent mode with aria-selected=true", () => {
    render(<SidebarToggle mode="agent" onModeChange={vi.fn()} />);

    const agentBtn = screen.getByTestId("sidebar-toggle-agent");
    const filesBtn = screen.getByTestId("sidebar-toggle-files");

    expect(agentBtn.getAttribute("aria-selected")).toBe("true");
    expect(filesBtn.getAttribute("aria-selected")).toBe("false");
  });

  // 3. test_sidebar_toggle_switches_to_files
  it("calls onModeChange with 'files' when Files button clicked", () => {
    const onModeChange = vi.fn();
    render(<SidebarToggle mode="agent" onModeChange={onModeChange} />);

    fireEvent.click(screen.getByTestId("sidebar-toggle-files"));
    expect(onModeChange).toHaveBeenCalledWith("files");
  });

  // 4. test_sidebar_toggle_switches_back_to_agent
  it("calls onModeChange with 'agent' when Agent button clicked from Files mode", () => {
    const onModeChange = vi.fn();
    render(<SidebarToggle mode="files" onModeChange={onModeChange} />);

    // In files mode, files should be selected
    expect(screen.getByTestId("sidebar-toggle-files").getAttribute("aria-selected")).toBe("true");
    expect(screen.getByTestId("sidebar-toggle-agent").getAttribute("aria-selected")).toBe("false");

    fireEvent.click(screen.getByTestId("sidebar-toggle-agent"));
    expect(onModeChange).toHaveBeenCalledWith("agent");
  });

  // 5. test_sidebar_toggle_keyboard_shortcut
  it("Cmd+Shift+E toggles sidebarMode via keyboard shortcut in store", () => {
    // Simulate the keyboard handler that Shell wires up
    const store = useWorkspaceStore.getState();
    expect(store.sidebarMode).toBe("agent");

    // Toggle to files
    act(() => {
      useWorkspaceStore.getState().toggleSidebarMode();
    });
    expect(useWorkspaceStore.getState().sidebarMode).toBe("files");

    // Toggle back to agent
    act(() => {
      useWorkspaceStore.getState().toggleSidebarMode();
    });
    expect(useWorkspaceStore.getState().sidebarMode).toBe("agent");
  });

  // 6. test_sidebar_toggle_persists_state
  it("setSidebarMode persists to .local.toml via IPC when project is open", () => {
    // Set up a current project
    useWorkspaceStore.setState({
      currentProject: {
        path: "/home/user/my-project",
        name: "my-project",
        has_helios: true,
        helios_md_exists: false,
      },
    });

    (commands.projectWriteLocalSetting as Mock).mockResolvedValue({
      status: "ok",
      data: null,
    });

    act(() => {
      useWorkspaceStore.getState().setSidebarMode("files");
    });

    expect(useWorkspaceStore.getState().sidebarMode).toBe("files");
    expect(commands.projectWriteLocalSetting).toHaveBeenCalledWith(
      "/home/user/my-project",
      "sidebar_mode",
      "files",
    );
  });
});

describe("FileTreePanel", () => {
  beforeEach(() => {
    resetWorkspaceStore();
    vi.clearAllMocks();
  });

  // 7. test_file_tree_panel_renders_placeholder
  it("renders placeholder with 'File tree coming in beta' message", () => {
    // Set a current project so the panel renders the placeholder (not "No project open")
    useWorkspaceStore.setState({
      currentProject: {
        path: "/home/user/my-project",
        name: "my-project",
        has_helios: true,
        helios_md_exists: true,
      },
    });

    render(<FileTreePanel />);

    const panel = screen.getByTestId("file-tree-panel");
    expect(panel).toBeDefined();
    expect(panel.textContent).toContain("File tree coming in beta");
    expect(panel.textContent).toContain("my-project");
  });

  // 8. test_file_tree_panel_edit_helios_md_button
  it("renders 'Edit HELIOS.md' button that opens editor on click", async () => {
    useWorkspaceStore.setState({
      currentProject: {
        path: "/home/user/my-project",
        name: "my-project",
        has_helios: true,
        helios_md_exists: true,
      },
    });

    (commands.projectReadHeliosMd as Mock).mockResolvedValue({
      status: "ok",
      data: "# My Project\n\nInstructions here.",
    });

    render(<FileTreePanel />);

    const editBtn = screen.getByTestId("edit-helios-md");
    expect(editBtn).toBeDefined();
    expect(editBtn.textContent).toContain("Edit HELIOS.md");

    // Click to open editor
    await act(async () => {
      fireEvent.click(editBtn);
    });

    // Editor should now be visible (textarea + save/close buttons)
    const editor = screen.getByTestId("helios-md-editor");
    expect(editor).toBeDefined();
    expect(editor.tagName.toLowerCase()).toBe("textarea");

    const saveBtn = screen.getByTestId("helios-md-save");
    const closeBtn = screen.getByTestId("helios-md-close");
    expect(saveBtn).toBeDefined();
    expect(closeBtn).toBeDefined();
  });
});
