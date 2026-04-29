import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => {
  class MockChannel {
    onmessage: unknown = null;
  }
  return { invoke: vi.fn(), Channel: MockChannel };
});

let scheduleIdCounter = 0;
const mockSendMessage = vi.fn();
const mockResumeSession = vi.fn().mockResolvedValue({ status: "ok", data: [] });
const mockScheduleAdd = vi.fn().mockImplementation(
  (prompt: string, scheduledAt: number, sessionId: string | null, projectId: string | null) => {
    const id = `sched_test_${++scheduleIdCounter}`;
    return Promise.resolve({
      status: "ok" as const,
      data: {
        id,
        prompt,
        scheduled_at: scheduledAt,
        created_at: Date.now(),
        status: "pending",
        session_id: sessionId,
        project_id: projectId,
        result: null,
      },
    });
  },
);
const mockScheduleCancel = vi.fn().mockResolvedValue({ status: "ok", data: null });
const mockScheduleList = vi.fn().mockResolvedValue({ status: "ok", data: [] });
const mockScheduleClearCompleted = vi.fn().mockResolvedValue({ status: "ok", data: null });

vi.mock("../../ipc/bindings", () => ({
  commands: {
    sendMessage: (...args: unknown[]) => mockSendMessage(...args),
    resumeSession: (...args: unknown[]) => mockResumeSession(...args),
    scheduleAdd: (...args: unknown[]) => mockScheduleAdd(...args),
    scheduleCancel: (...args: unknown[]) => mockScheduleCancel(...args),
    scheduleList: (...args: unknown[]) => mockScheduleList(...args),
    scheduleClearCompleted: (...args: unknown[]) => mockScheduleClearCompleted(...args),
  },
}));

vi.mock("@tauri-apps/plugin-notification", () => ({
  sendNotification: vi.fn(),
  isPermissionGranted: vi.fn().mockResolvedValue(true),
  requestPermission: vi.fn().mockResolvedValue("granted"),
}));

import { useScheduleStore } from "../../stores/schedule-store";
import { executeDueTasks } from "../use-schedule-executor";

describe("executeDueTasks", () => {
  const NOW = new Date("2026-04-27T10:00:00.000Z").getTime();

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    useScheduleStore.setState({ tasks: [], loading: false });
    scheduleIdCounter = 0;
    mockSendMessage.mockReset();
    mockResumeSession.mockReset().mockResolvedValue({ status: "ok", data: [] });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("does nothing when there are no tasks", async () => {
    await executeDueTasks();
    expect(mockSendMessage).not.toHaveBeenCalled();
  });

  it("does nothing when tasks are pending but not yet due", async () => {
    await useScheduleStore.getState().addTask(
      "check tests",
      NOW + 60_000,
      "sess_1",
    );
    await executeDueTasks();
    expect(mockSendMessage).not.toHaveBeenCalled();
  });

  it("executes a due task and updates status to completed", async () => {
    mockSendMessage.mockResolvedValue({ status: "ok", data: null });
    const id = await useScheduleStore.getState().addTask(
      "check tests",
      NOW - 1000,
      "sess_1",
    );

    await executeDueTasks();

    expect(mockSendMessage).toHaveBeenCalledTimes(1);
    expect(mockSendMessage).toHaveBeenCalledWith(
      "check tests",
      "sess_1",
      null,
      null,
      expect.anything(),
      expect.anything(),
    );

    const task = useScheduleStore.getState().tasks.find((t) => t.id === id);
    expect(task?.status).toBe("completed");
  });

  it("marks task as failed when sendMessage returns error", async () => {
    mockSendMessage.mockResolvedValue({
      status: "error",
      error: "model error",
    });
    const id = await useScheduleStore.getState().addTask(
      "fail task",
      NOW - 1000,
      "sess_1",
    );

    await executeDueTasks();

    const task = useScheduleStore.getState().tasks.find((t) => t.id === id);
    expect(task?.status).toBe("failed");
    expect(task?.result).toBe("model error");
  });

  it("marks task as failed when sendMessage throws", async () => {
    mockSendMessage.mockRejectedValue(new Error("network error"));
    const id = await useScheduleStore.getState().addTask(
      "crash task",
      NOW - 1000,
      "sess_1",
    );

    await executeDueTasks();

    const task = useScheduleStore.getState().tasks.find((t) => t.id === id);
    expect(task?.status).toBe("failed");
    expect(task?.result).toBe("network error");
  });

  it("executes multiple due tasks sequentially", async () => {
    mockSendMessage.mockResolvedValue({ status: "ok", data: null });
    await useScheduleStore.getState().addTask("task A", NOW - 2000, "sess_1");
    await useScheduleStore.getState().addTask("task B", NOW - 1000, "sess_1");

    await executeDueTasks();

    expect(mockSendMessage).toHaveBeenCalledTimes(2);
  });

  it("skips tasks that are already running", async () => {
    mockSendMessage.mockResolvedValue({ status: "ok", data: null });
    const id = await useScheduleStore.getState().addTask(
      "running task",
      NOW - 1000,
      "sess_1",
    );
    useScheduleStore.getState().updateStatus(id, "running");

    await executeDueTasks();

    expect(mockSendMessage).not.toHaveBeenCalled();
  });
});
