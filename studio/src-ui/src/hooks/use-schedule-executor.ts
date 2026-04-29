import { useEffect, useRef } from "react";
import { Channel } from "@tauri-apps/api/core";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { useScheduleStore } from "../stores/schedule-store";
import { commands } from "../ipc/bindings";
import type { StudioEvent } from "../ipc/bindings";

const POLL_INTERVAL_MS = 30_000;

let executing = false;

async function notify(title: string, body: string): Promise<void> {
  try {
    let granted = await isPermissionGranted();
    if (!granted) {
      const permission = await requestPermission();
      granted = permission === "granted";
    }
    if (granted) {
      sendNotification({ title, body });
    }
  } catch {
    // Notification API unavailable (e.g., during tests) — silently skip
  }
}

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

      // Resume the session first so the backend loads conversation history,
      // matching Codex's thread automation pattern (context preservation).
      if (task.sessionId) {
        await commands.resumeSession(task.sessionId, channel);
      }

      const result = await commands.sendMessage(
        task.prompt,
        task.sessionId ?? null,
        null,
        null,
        false,
        channel,
      );
      if (result.status === "error") {
        updateStatus(task.id, "failed", String(result.error));
        void notify("Scheduled task failed", task.prompt);
      } else {
        updateStatus(task.id, "completed");
        void notify("Scheduled task completed", task.prompt);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : String(err);
      updateStatus(task.id, "failed", msg);
      void notify("Scheduled task failed", task.prompt);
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
