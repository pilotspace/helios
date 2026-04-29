/**
 * Zustand store for project management.
 *
 * Thin IPC cache backed by Rust ProjectService (services/project.rs).
 * All state lives in the Tauri backend; this store syncs via IPC commands.
 *
 * SET-06: Projects are the scope boundary for sessions, memory, and artifacts.
 * Plan 12-07: Frontend CRUD store wrapping 5 IPC commands from Plan 12-01.
 */
import { create } from "zustand";
import { commands } from "../ipc/bindings";
import type { Project } from "../ipc/bindings";

export type { Project };

interface ProjectState {
  /** List of projects (Active + Archived, excludes Deleted). */
  projects: Project[];

  /** Whether a load/refresh is in progress. */
  isLoading: boolean;

  /** Last error message from a failed IPC call, or null. */
  error: string | null;

  /**
   * Fetch all projects from backend and replace store contents.
   * Sets isLoading during fetch.
   */
  loadProjects(): Promise<void>;

  /**
   * Create a new project via IPC and add it to the store.
   * @param name - Project display name.
   * @param description - Optional description.
   */
  createProject(name: string, description?: string): Promise<void>;

  /**
   * Rename a project via IPC and update store.
   * @param id - Project ID to rename.
   * @param newName - New display name.
   */
  renameProject(id: string, newName: string): Promise<void>;

  /**
   * Archive a project via IPC and update store.
   * @param id - Project ID to archive.
   */
  archiveProject(id: string): Promise<void>;

  /**
   * Permanently delete a project via IPC and remove from store.
   * Backend re-validates confirm_name independently (T-12-17).
   * @param id - Project ID to delete.
   * @param confirmName - Exact project name for confirmation.
   */
  deleteProject(id: string, confirmName: string): Promise<void>;
}

export const useProjectStore = create<ProjectState>()((set) => ({
  projects: [],
  isLoading: false,
  error: null,

  async loadProjects() {
    set({ isLoading: true, error: null });
    try {
      const result = await commands.projectList();
      if (result.status === "ok") {
        set({ projects: result.data });
      } else {
        set({ error: String(result.error) });
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Failed to load projects" });
    } finally {
      set({ isLoading: false });
    }
  },

  async createProject(name, description) {
    set({ error: null });
    try {
      const result = await commands.projectCreate(name, description ?? null);
      if (result.status === "ok") {
        set((state) => ({ projects: [...state.projects, result.data] }));
      } else {
        set({ error: String(result.error) });
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Failed to create project" });
    }
  },

  async renameProject(id, newName) {
    set({ error: null });
    try {
      const result = await commands.projectRename(id, newName);
      if (result.status === "ok") {
        set((state) => ({
          projects: state.projects.map((p) =>
            p.id === id ? result.data : p,
          ),
        }));
      } else {
        set({ error: String(result.error) });
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Failed to rename project" });
    }
  },

  async archiveProject(id) {
    set({ error: null });
    try {
      const result = await commands.projectArchive(id);
      if (result.status === "ok") {
        set((state) => ({
          projects: state.projects.map((p) =>
            p.id === id ? result.data : p,
          ),
        }));
      } else {
        set({ error: String(result.error) });
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Failed to archive project" });
    }
  },

  async deleteProject(id, confirmName) {
    set({ error: null });
    try {
      const result = await commands.projectDelete(id, confirmName);
      if (result.status === "ok") {
        set((state) => ({
          projects: state.projects.filter((p) => p.id !== id),
        }));
      } else {
        set({ error: String(result.error) });
      }
    } catch (e) {
      set({ error: e instanceof Error ? e.message : "Failed to delete project" });
    }
  },
}));
