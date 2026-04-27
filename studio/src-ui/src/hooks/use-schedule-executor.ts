import { useEffect, useRef } from "react";
import { Channel } from "@tauri-apps/api/core";
import { useScheduleStore } from "../stores/schedule-store";
import { commands } from "../ipc/bindings";
import type { StudioEvent } from "../ipc/bindings";

const POLL_INTERVAL_MS = 30_000;

let executing = false;

/**
 * Testable core: check for due tasks and execute them sequentially.
 *
 * Guarded by `executing` flag to prevent concurrent ticks from
 * double-firing the same task.
 *
 * NOTE: setInterval is throttled to ~1 min+ when the window loses focus
 * on macOS/Chromium. This executor only fires reliably while the app is
 * in the foreground. Background-reliable scheduling requires a Tauri
 * backend timer (future enhancement).
 */
export async function executeDueTasks(): Promise<void> {
  if (executing) return;
  executing = true;

  try {
    return await executeDueTasksInner();
  } finally {
    executing = false;
  }
}

async function executeDueTasksInner(): Promise<void> {
  const { tasks, updateStatus } = useScheduleStore.getState();
  const due = tasks.filter(
    (t) => t.status === "pending" && t.scheduledAt <= Date.now(),
  );

  for (const task of due) {
    updateStatus(task.id, "running");
    try {
      const channel = new Channel<StudioEvent>();
      const result = await commands.sendMessage(
        task.prompt,
        task.sessionId ?? null,
        null,
        channel,
      );
      if (result.status === "error") {
        updateStatus(task.id, "failed", String(result.error));
      } else {
        updateStatus(task.id, "completed");
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      updateStatus(task.id, "failed", msg);
    }
  }
}

export function useScheduleExecutor(): void {
  const intervalRef = useRef<ReturnType<typeof setInterval> | null>(null);

  useEffect(() => {
    intervalRef.current = setInterval(() => {
      void executeDueTasks();
    }, POLL_INTERVAL_MS);

    return () => {
      if (intervalRef.current) clearInterval(intervalRef.current);
    };
  }, []);
}
