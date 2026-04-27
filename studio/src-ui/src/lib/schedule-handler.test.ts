import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("../stores/session-store", () => ({
  useSessionStore: {
    getState: () => ({ activeSessionId: "sess_1" }),
  },
}));

import { toast } from "sonner";
import { handleScheduleCommand } from "./schedule-handler";
import { useScheduleStore } from "../stores/schedule-store";

describe("handleScheduleCommand", () => {
  const NOW = new Date("2026-04-27T10:00:00.000Z").getTime();

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    useScheduleStore.setState({ tasks: [] });
    vi.mocked(toast.success).mockClear();
    vi.mocked(toast.error).mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("returns false for non-schedule input", () => {
    expect(handleScheduleCommand("hello world")).toBe(false);
    expect(handleScheduleCommand("/plan something")).toBe(false);
  });

  it("shows error toast for /schedule with no arguments", () => {
    expect(handleScheduleCommand("/schedule")).toBe(true);
    expect(toast.error).toHaveBeenCalledWith(
      "Usage: /schedule <time> <prompt>",
      expect.any(Object),
    );
  });

  it("shows error toast for invalid time format", () => {
    expect(handleScheduleCommand("/schedule tomorrow do stuff")).toBe(true);
    expect(toast.error).toHaveBeenCalledWith(
      "Invalid time format",
      expect.any(Object),
    );
  });

  it("shows error toast for time with no prompt", () => {
    expect(handleScheduleCommand("/schedule in 2h")).toBe(true);
    expect(toast.error).toHaveBeenCalledWith(
      "Missing prompt after time",
      expect.any(Object),
    );
  });

  it("creates a scheduled task for valid input", () => {
    expect(handleScheduleCommand("/schedule in 2h check test results")).toBe(true);
    expect(toast.success).toHaveBeenCalled();

    const tasks = useScheduleStore.getState().tasks;
    expect(tasks).toHaveLength(1);
    const task = tasks[0]!;
    expect(task.prompt).toBe("check test results");
    expect(task.scheduledAt).toBe(NOW + 2 * 60 * 60 * 1000);
    expect(task.sessionId).toBe("sess_1");
    expect(task.status).toBe("pending");
  });

  it("creates task for 'at HH:MM' format", () => {
    expect(handleScheduleCommand("/schedule at 14:30 run deployment")).toBe(true);
    const tasks = useScheduleStore.getState().tasks;
    expect(tasks).toHaveLength(1);
    expect(tasks[0]!.prompt).toBe("run deployment");
  });

  it("is case-insensitive for /schedule prefix", () => {
    expect(handleScheduleCommand("/Schedule in 30m do thing")).toBe(true);
    expect(useScheduleStore.getState().tasks).toHaveLength(1);
  });
});
