import { toast } from "sonner";
import { parseScheduleTime } from "./parse-schedule-time";
import { useScheduleStore } from "../stores/schedule-store";
import { useRecurringScheduleStore } from "../stores/recurring-schedule-store";
import { useSessionStore } from "../stores/session-store";

const SCHEDULE_RE = /^\/schedule(\s|$)/i;

/** Expand cron aliases (mirrors Rust expand_alias). */
function expandCronAlias(expr: string): string {
  switch (expr.trim()) {
    case "@hourly": return "0 * * * *";
    case "@daily":
    case "@midnight": return "0 0 * * *";
    case "@weekly": return "0 0 * * 0";
    case "@monthly": return "0 0 1 * *";
    case "@yearly":
    case "@annually": return "0 0 1 1 *";
    default: return expr.trim();
  }
}

/** Handle `/schedule run <prompt> every <cron>` recurring syntax. */
function handleRecurringCommand(body: string): boolean {
  const m = /^run\s+(.+?)\s+every\s+(.+)$/i.exec(body);
  if (!m) return false;

  const prompt = m[1]?.trim() ?? "";
  const cron = expandCronAlias(m[2]?.trim() ?? "");

  if (!prompt || !cron) {
    toast.error("Missing prompt or cron", {
      description: "Usage: /schedule run <prompt> every <cron>",
    });
    return true;
  }

  useRecurringScheduleStore
    .getState()
    .add(prompt, cron)
    .then(() => {
      toast.success("Recurring schedule added", {
        description: `"${prompt.length > 40 ? prompt.slice(0, 37) + "..." : prompt}" · ${cron}`,
      });
    })
    .catch((err: unknown) => {
      toast.error("Failed to add schedule", {
        description: err instanceof Error ? err.message : String(err),
      });
    });

  return true;
}

/**
 * Intercept "/schedule …" commands from the composer.
 *
 * Supported formats:
 *   /schedule run <prompt> every <cron>     → recurring cron schedule (T6)
 *   /schedule in 2h check test results      → one-shot task (existing)
 *   /schedule at 14:30 run deployment       → one-shot task (existing)
 *
 * Returns true if consumed, false if it should be sent to the model normally.
 */
export function handleScheduleCommand(input: string): boolean {
  if (!SCHEDULE_RE.test(input)) return false;

  const body = input.replace(/^\/schedule\s*/i, "").trim();
  if (!body) {
    toast.error("Usage: /schedule run <prompt> every <cron>  OR  /schedule in 2h <prompt>", {
      description: "Examples: /schedule run tests every @daily  |  /schedule in 2h check results",
    });
    return true;
  }

  // Try recurring syntax first.
  if (handleRecurringCommand(body)) return true;

  // Fall through to one-shot time parsing.
  const timeMatch = body.match(/^(in\s+\d+\s*[smhd]|at\s+\d{1,2}:\d{2})\s*/i);
  if (!timeMatch) {
    toast.error("Invalid schedule format", {
      description:
        "Recurring: /schedule run <prompt> every <cron>  |  One-shot: /schedule in 30m <prompt>",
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
  const timeStr = new Date(scheduledAt).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
  });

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
