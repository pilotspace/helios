import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => {
  class MockChannel {
    onmessage: unknown = null;
  }
  return { invoke: vi.fn(), Channel: MockChannel };
});

const mockSendMessage = vi.fn();
const mockResumeSession = vi.fn().mockResolvedValue({ status: "ok", data: [] });
vi.mock("../../ipc/bindings", () => ({
  commands: {
    sendMessage: (...args: unknown[]) => mockSendMessage(...args),
    resumeSession: (...args: unknown[]) => mockResumeSession(...args),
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
    useScheduleStore.setState({ tasks: [] });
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
    useScheduleStore.getState().addTask(
      "check tests",
      NOW + 60_000,
      "sess_1",
    );
    await executeDueTasks();
    expect(mockSendMessage).not.toHaveBeenCalled();
  });

  it("executes a due task and updates status to completed", async () => {
    mockSendMessage.mockResolvedValue({ status: "ok", data: null });
    const id = useScheduleStore.getState().addTask(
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
    const id = useScheduleStore.getState().addTask(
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
    const id = useScheduleStore.getState().addTask(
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
    useScheduleStore.getState().addTask("task A", NOW - 2000, "sess_1");
    useScheduleStore.getState().addTask("task B", NOW - 1000, "sess_1");

    await executeDueTasks();

    expect(mockSendMessage).toHaveBeenCalledTimes(2);
  });

  it("skips tasks that are already running", async () => {
    mockSendMessage.mockResolvedValue({ status: "ok", data: null });
    const id = useScheduleStore.getState().addTask(
      "running task",
      NOW - 1000,
      "sess_1",
    );
    useScheduleStore.getState().updateStatus(id, "running");

    await executeDueTasks();

    expect(mockSendMessage).not.toHaveBeenCalled();
  });
});
