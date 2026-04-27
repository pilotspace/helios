/**
 * Schedule store — thin IPC cache backed by Rust scheduler service.
 *
 * All state lives in the Tauri backend (services/scheduler.rs) and persists
 * to {app_data_dir}/schedules.json. This store is a read-through cache
 * that syncs via IPC commands.
 *
 * GAP-B2 competitive gap closure.
 */
import { create } from "zustand";
import { commands } from "../ipc/bindings";
import type { ScheduledTaskResponse } from "../ipc/bindings";

export type ScheduleStatus = "pending" | "running" | "completed" | "failed";

export interface ScheduledTask {
  id: string;
  prompt: string;
  scheduledAt: number;
  createdAt: number;
  status: ScheduleStatus;
  sessionId?: string;
  projectId?: string;
  result?: string;
}

function fromBackend(r: ScheduledTaskResponse): ScheduledTask {
  return {
    id: r.id,
    prompt: r.prompt,
    scheduledAt: r.scheduled_at,
    createdAt: r.created_at,
    status: r.status as ScheduleStatus,
    sessionId: r.session_id ?? undefined,
    projectId: r.project_id ?? undefined,
    result: r.result ?? undefined,
  };
}

interface ScheduleState {
  tasks: ScheduledTask[];
  loading: boolean;

  /** Fetch all tasks from backend. Call on mount. */
  refresh(): Promise<void>;
  /** Add a task via backend IPC. Returns the new task ID. */
  addTask(prompt: string, scheduledAt: number, sessionId?: string, projectId?: string): Promise<string>;
  /** Cancel/remove a task via backend IPC. */
  removeTask(id: string): Promise<void>;
  /** Local-only status update for optimistic UI during execution. */
  updateStatus(id: string, status: ScheduleStatus, result?: string): void;
  /** Get pending tasks (local filter). */
  getPendingTasks(): ScheduledTask[];
  /** Get due tasks (local filter). */
  getDueTasks(): ScheduledTask[];
  /** Clear completed/failed tasks via backend IPC. */
  clearCompleted(): Promise<void>;
}

export const useScheduleStore = create<ScheduleState>()((set, get) => ({
  tasks: [],
  loading: false,

  async refresh() {
    set({ loading: true });
    try {
      const result = await commands.scheduleList();
      if (result.status === "ok") {
        set({ tasks: result.data.map(fromBackend) });
      }
    } finally {
      set({ loading: false });
    }
  },

  async addTask(prompt, scheduledAt, sessionId, projectId) {
    const result = await commands.scheduleAdd(
      prompt,
      scheduledAt,
      sessionId ?? null,
      projectId ?? null,
    );
    if (result.status === "ok") {
      const task = fromBackend(result.data);
      set((state) => ({ tasks: [...state.tasks, task] }));
      return task.id;
    }
    throw new Error(result.status === "error" ? result.error : "Unknown error");
  },

  async removeTask(id) {
    const result = await commands.scheduleCancel(id);
    if (result.status === "ok") {
      set((state) => ({ tasks: state.tasks.filter((t) => t.id !== id) }));
    }
  },

  updateStatus(id, status, result) {
    set((state) => ({
      tasks: state.tasks.map((t) =>
        t.id === id ? { ...t, status, result } : t,
      ),
    }));
  },

  getPendingTasks() {
    return get().tasks.filter((t) => t.status === "pending");
  },

  getDueTasks() {
    const now = Date.now();
    return get().tasks.filter((t) => t.status === "pending" && t.scheduledAt <= now);
  },

  async clearCompleted() {
    const result = await commands.scheduleClearCompleted();
    if (result.status === "ok") {
      set((state) => ({
        tasks: state.tasks.filter(
          (t) => t.status !== "completed" && t.status !== "failed",
        ),
      }));
    }
  },
}));
