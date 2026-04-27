/**
 * Schedule store — manages wake-up automations for the agent.
 *
 * Enables scheduling future work that the agent will pick up
 * automatically, matching Codex Desktop's scheduled automations
 * and Claude Code's /schedule routines.
 *
 * Memory-first design: each scheduled task stores a Lunaris episode
 * reference so the agent can recall full context when it wakes up.
 *
 * GAP-B1 competitive gap closure.
 */
import { create } from "zustand";
import { persist } from "zustand/middleware";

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

interface ScheduleState {
  tasks: ScheduledTask[];

  addTask(prompt: string, scheduledAt: number, sessionId?: string, projectId?: string): string;
  removeTask(id: string): void;
  updateStatus(id: string, status: ScheduleStatus, result?: string): void;
  getPendingTasks(): ScheduledTask[];
  getDueTasks(): ScheduledTask[];
  clearCompleted(): void;
}

function generateId(): string {
  return `sched_${Date.now()}_${Math.random().toString(36).slice(2, 8)}`;
}

export const useScheduleStore = create<ScheduleState>()(
  persist(
    (set, get) => ({
      tasks: [],

      addTask(prompt, scheduledAt, sessionId, projectId) {
        const id = generateId();
        const task: ScheduledTask = {
          id,
          prompt,
          scheduledAt,
          createdAt: Date.now(),
          status: "pending",
          sessionId,
          projectId,
        };
        set((state) => ({ tasks: [...state.tasks, task] }));
        return id;
      },

      removeTask(id) {
        set((state) => ({
          tasks: state.tasks.filter((t) => t.id !== id),
        }));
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
        return get()
          .tasks.filter((t) => t.status === "pending" && t.scheduledAt <= now);
      },

      clearCompleted() {
        set((state) => ({
          tasks: state.tasks.filter(
            (t) => t.status !== "completed" && t.status !== "failed",
          ),
        }));
      },
    }),
    { name: "helios-schedules" },
  ),
);
