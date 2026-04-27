import { toast } from "sonner";
import { parseScheduleTime } from "./parse-schedule-time";
import { useScheduleStore } from "../stores/schedule-store";
import { useSessionStore } from "../stores/session-store";

const SCHEDULE_RE = /^\/schedule(\s|$)/i;

/**
 * Intercept "/schedule <time> <prompt>" from the composer.
 *
 * Expected formats:
 *   /schedule in 2h check test results
 *   /schedule at 14:30 run deployment
 *
 * Returns true if the input was a valid /schedule command (consumed),
 * false if it should be sent to the model normally.
 */
export function handleScheduleCommand(input: string): boolean {
  if (!SCHEDULE_RE.test(input)) return false;

  const body = input.replace(/^\/schedule\s*/i, "").trim();
  if (!body) {
    toast.error("Usage: /schedule <time> <prompt>", {
      description: "Example: /schedule in 2h check test results",
    });
    return true;
  }

  const timeMatch = body.match(/^(in\s+\d+\s*[smhd]|at\s+\d{1,2}:\d{2})\s*/i);
  if (!timeMatch) {
    toast.error("Invalid time format", {
      description: "Use 'in Xm/Xh/Xd' or 'at HH:MM'. Example: /schedule in 30m review PR",
    });
    return true;
  }

  const timeExpr = timeMatch[1] ?? "";
  const prompt = body.slice(timeMatch[0]?.length ?? 0).trim();
  if (!prompt) {
    toast.error("Missing prompt after time", {
      description: "Example: /schedule in 2h check test results",
    });
    return true;
  }

  const scheduledAt = parseScheduleTime(timeExpr);
  if (!scheduledAt) {
    toast.error("Could not parse time expression", {
      description: `"${timeExpr}" is not valid. Use 'in 30m', 'in 2h', or 'at 14:30'.`,
    });
    return true;
  }

  const sessionId = useSessionStore.getState().activeSessionId ?? undefined;

  const when = new Date(scheduledAt);
  const timeStr = when.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

  useScheduleStore
    .getState()
    .addTask(prompt, scheduledAt, sessionId)
    .then((id) => {
      toast.success(`Scheduled for ${timeStr}`, {
        description: prompt.length > 60 ? prompt.slice(0, 57) + "..." : prompt,
        action: {
          label: "Undo",
          onClick: () => void useScheduleStore.getState().removeTask(id),
        },
      });
    })
    .catch(() => {
      toast.error("Failed to schedule task");
    });

  return true;
}
