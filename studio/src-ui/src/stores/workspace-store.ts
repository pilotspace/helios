/**
 * Zustand store for workspace/project lifecycle.
 *
 * Wraps filesystem-based project IPC commands (project_open, project_create_*,
 * project_list_recents, etc.). Separate from useProjectStore which manages
 * the SET-06 project metadata CRUD.
 *
 * Phase 14a Task 6: ProjectPicker — the first screen users see.
 * Phase 14a Task 7: sidebarMode persistence via project_write_local_setting.
 */
import { create } from "zustand";
import { commands } from "../ipc/bindings";
import type { ProjectInfo, RecentProjectResponse } from "../ipc/bindings";

/** Sidebar panel mode — which panel the sidebar displays. */
export type SidebarMode = "agent" | "files";

/** Validate a string as SidebarMode, returning 'agent' as default. */
function parseSidebarMode(value: string | null | undefined): SidebarMode {
  if (value === "agent" || value === "files") return value;
  return "agent";
}

/**
 * Hydrate sidebarMode from `.helios/.local.toml` for a project path.
 * Returns 'agent' on any failure (file missing, invalid TOML, etc.).
 */
async function hydrateSidebarMode(projectPath: string): Promise<SidebarMode> {
  try {
    const result = await commands.projectReadLocalSetting(projectPath, "sidebar_mode");
    if (result.status === "ok") {
      return parseSidebarMode(result.data);
    }
  } catch {
    // Silent — first-run or corrupted TOML defaults to 'agent'.
  }
  return "agent";
}

interface WorkspaceState {
  /** Currently open project, or null if no project is open. */
  currentProject: ProjectInfo | null;

  /** Recently opened projects for the picker. */
  recents: RecentProjectResponse[];

  /** Whether a workspace operation is in progress. */
  isLoading: boolean;

  /** Last error message, or null. */
  error: string | null;

  /** Computed: true when a project is currently open. */
  readonly isProjectOpen: boolean;

  /** Sidebar panel mode — 'agent' shows sessions, 'files' shows file tree. */
  sidebarMode: SidebarMode;

  /** Open an existing project directory. */
  openProject(path: string): Promise<void>;

  /** Create a new named workspace under a parent directory. */
  createWorkspace(parentDir: string, name: string): Promise<void>;

  /** Create a timestamped scratch workspace. */
  createScratch(): Promise<void>;

  /** Load the recents list from the backend. */
  loadRecents(): Promise<void>;

  /** Pin a project path to the top of recents. */
  pinRecent(path: string): Promise<void>;

  /** Unpin a project path from the top of recents. */
  unpinRecent(path: string): Promise<void>;

  /** Remove a project from recents. */
  removeRecent(path: string): Promise<void>;

  /** Set sidebar mode and persist to .local.toml (fire-and-forget). */
  setSidebarMode(mode: SidebarMode): void;

  /** Toggle sidebarMode between 'agent' and 'files'. */
  toggleSidebarMode(): void;
}

export const useWorkspaceStore = create<WorkspaceState>()((set, get) => ({
  currentProject: null,
  recents: [],
  isLoading: false,
  error: null,
  sidebarMode: "agent" as SidebarMode,

  get isProjectOpen() {
    return get().currentProject !== null;
  },

  async openProject(path: string) {
    set({ isLoading: true, error: null });
    const result = await commands.projectOpen(path);
    if (result.status === "ok") {
      set({ currentProject: result.data, isLoading: false });
      // Hydrate per-project sidebar mode from .local.toml
      const mode = await hydrateSidebarMode(result.data.path);
      set({ sidebarMode: mode });
    } else {
      set({ error: result.error, isLoading: false, currentProject: null });
    }
  },

  async createWorkspace(parentDir: string, name: string) {
    set({ isLoading: true, error: null });
    const result = await commands.projectCreateWorkspace(parentDir, name);
    if (result.status === "ok") {
      set({ currentProject: result.data, isLoading: false, sidebarMode: "agent" });
    } else {
      set({ error: result.error, isLoading: false });
    }
  },

  async createScratch() {
    set({ isLoading: true, error: null });
    const result = await commands.projectCreateScratch();
    if (result.status === "ok") {
      set({ currentProject: result.data, isLoading: false, sidebarMode: "agent" });
    } else {
      set({ error: result.error, isLoading: false });
    }
  },

  async loadRecents() {
    const result = await commands.projectListRecents();
    if (result.status === "ok") {
      set({ recents: result.data });
    }
  },

  async pinRecent(path: string) {
    await commands.projectPinRecent(path);
    await get().loadRecents();
  },

  async unpinRecent(path: string) {
    await commands.projectUnpinRecent(path);
    await get().loadRecents();
  },

  async removeRecent(path: string) {
    await commands.projectRemoveRecent(path);
    await get().loadRecents();
  },

  setSidebarMode(mode: SidebarMode) {
    set({ sidebarMode: mode });
    // Fire-and-forget persistence — no-op if no project is open
    const project = get().currentProject;
    if (project) {
      void commands.projectWriteLocalSetting(project.path, "sidebar_mode", mode).catch(() => {
        // Silent — persistence failure is non-critical
      });
    }
  },

  toggleSidebarMode() {
    const current = get().sidebarMode;
    get().setSidebarMode(current === "agent" ? "files" : "agent");
  },
}));
