/**
 * Recurring schedule store — cron-driven schedules backed by
 * `~/.helios/schedules.toml` via Rust IPC (T6, Phase 19).
 *
 * Mirrors the daemon's RecurringSchedule model. The daemon reads the same
 * TOML file and fires schedules headlessly; Studio reads/writes it for CRUD.
 */
import { create } from "zustand";
import { commands } from "../ipc/bindings";
import type { RecurringScheduleEntry } from "../ipc/bindings";

export type { RecurringScheduleEntry };

interface RecurringScheduleState {
  entries: RecurringScheduleEntry[];
  loading: boolean;

  /** Fetch all recurring schedules from backend. */
  refresh(): Promise<void>;
  /** Add a new recurring schedule with cron validation. */
  add(prompt: string, cron: string, sessionId?: string, projectId?: string): Promise<RecurringScheduleEntry>;
  /** Cancel (remove) a recurring schedule. */
  cancel(id: string): Promise<void>;
  /** Trigger an immediate run of a recurring schedule. */
  runNow(id: string): Promise<void>;
}

export const useRecurringScheduleStore = create<RecurringScheduleState>()(
  (set, _get) => ({
    entries: [],
    loading: false,

    async refresh() {
      set({ loading: true });
      try {
        const result = await commands.scheduleListRecurring();
        if (result.status === "ok") {
          set({ entries: result.data });
        }
      } finally {
        set({ loading: false });
      }
    },

    async add(prompt, cron, sessionId, projectId) {
      const result = await commands.scheduleAddRecurring(
        prompt,
        cron,
        sessionId ?? null,
        projectId ?? null,
      );
      if (result.status === "ok") {
        set((state) => ({ entries: [...state.entries, result.data] }));
        return result.data;
      }
      const errMsg =
        result.status === "error" && result.error
          ? typeof result.error === "string"
            ? result.error
            : JSON.stringify(result.error)
          : "Unknown error";
      throw new Error(errMsg);
    },

    async cancel(id) {
      const result = await commands.scheduleCancelRecurring(id);
      if (result.status === "ok") {
        set((state) => ({ entries: state.entries.filter((e) => e.id !== id) }));
      }
    },

    async runNow(id) {
      await commands.scheduleRunNow(id);
    },
  }),
);
