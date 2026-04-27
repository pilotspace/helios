import { useEffect } from "react";
import { Clock, Trash2, CheckCircle2, XCircle, Loader2 } from "lucide-react";
import { useScheduleStore } from "../../stores/schedule-store";
import type { ScheduledTask, ScheduleStatus } from "../../stores/schedule-store";

function statusIcon(status: ScheduleStatus) {
  switch (status) {
    case "pending":
      return <Clock size={14} style={{ color: "var(--fg-tertiary,#6E6963)" }} />;
    case "running":
      return <Loader2 size={14} className="animate-spin" style={{ color: "var(--accent,#E8833A)" }} />;
    case "completed":
      return <CheckCircle2 size={14} style={{ color: "#5FB580" }} />;
    case "failed":
      return <XCircle size={14} style={{ color: "#D96565" }} />;
  }
}

function formatTime(ms: number): string {
  return new Date(ms).toLocaleString([], {
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

function TaskRow({ task }: { task: ScheduledTask }) {
  const removeTask = useScheduleStore((s) => s.removeTask);

  return (
    <div
      className="flex items-start gap-[10px] rounded-[8px] px-[12px] py-[10px]"
      style={{
        backgroundColor: "var(--bg-raised,#24211E)",
        border: "1px solid var(--border-subtle,#2A2724)",
      }}
    >
      <div className="mt-[2px] shrink-0">{statusIcon(task.status)}</div>
      <div className="flex-1 min-w-0">
        <p
          className="text-[13px] leading-[1.5] truncate"
          style={{ color: "var(--fg-primary,#F5F1EB)" }}
        >
          {task.prompt}
        </p>
        <p
          className="text-[11px] leading-[1.4] mt-[2px]"
          style={{ color: "var(--fg-tertiary,#6E6963)" }}
        >
          {task.status === "pending"
            ? `Scheduled for ${formatTime(task.scheduledAt)}`
            : task.status === "running"
              ? "Running..."
              : task.status === "completed"
                ? `Completed · created ${formatTime(task.createdAt)}`
                : `Failed · ${task.result ?? "unknown error"}`}
        </p>
      </div>
      <button
        onClick={() => void removeTask(task.id)}
        className="shrink-0 mt-[2px] rounded-[4px] p-[4px] hover:bg-[var(--bg-deep,#0D0C0B)] transition-colors"
        aria-label={`Delete scheduled task: ${task.prompt}`}
      >
        <Trash2 size={12} style={{ color: "var(--fg-tertiary,#6E6963)" }} />
      </button>
    </div>
  );
}

export function SchedulePanel() {
  const tasks = useScheduleStore((s) => s.tasks);
  const clearCompleted = useScheduleStore((s) => s.clearCompleted);
  const refresh = useScheduleStore((s) => s.refresh);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const pending = tasks.filter((t) => t.status === "pending" || t.status === "running");
  const done = tasks.filter((t) => t.status === "completed" || t.status === "failed");

  return (
    <div className="flex flex-col gap-[24px]">
      <div className="flex items-center justify-between">
        <h2
          className="text-[20px] font-semibold leading-[1.3] tracking-[-0.01em]"
          style={{ color: "var(--fg-primary,#F5F1EB)" }}
        >
          Scheduled Tasks
        </h2>
        {done.length > 0 && (
          <button
            onClick={() => void clearCompleted()}
            className="rounded-[6px] px-[10px] py-[4px] text-[12px] hover:bg-[var(--bg-raised,#24211E)] transition-colors"
            style={{
              color: "var(--fg-secondary,#A8A29A)",
              border: "1px solid var(--border-subtle,#2A2724)",
            }}
          >
            Clear completed
          </button>
        )}
      </div>

      <p
        className="text-[13px] leading-[1.5]"
        style={{ color: "var(--fg-secondary,#A8A29A)" }}
      >
        Schedule future tasks with <code className="text-[12px] px-[4px] py-[1px] rounded-[4px]" style={{ backgroundColor: "var(--bg-raised,#24211E)" }}>/schedule</code> in the composer.
        Example: <code className="text-[12px] px-[4px] py-[1px] rounded-[4px]" style={{ backgroundColor: "var(--bg-raised,#24211E)" }}>/schedule in 2h check test results</code>
      </p>

      {tasks.length === 0 ? (
        <div
          className="flex flex-col items-center gap-[12px] py-[32px] rounded-[12px] border border-[var(--border-subtle,#2A2724)]"
          style={{ backgroundColor: "var(--bg-raised,#24211E)" }}
        >
          <Clock size={24} style={{ color: "var(--fg-tertiary,#6E6963)" }} />
          <p className="text-[13px]" style={{ color: "var(--fg-tertiary,#6E6963)" }}>
            No scheduled tasks yet.
          </p>
        </div>
      ) : (
        <>
          {pending.length > 0 && (
            <div className="flex flex-col gap-[8px]">
              <span
                className="text-[12px] font-[450] uppercase tracking-[0.05em]"
                style={{ color: "var(--fg-secondary,#A8A29A)" }}
              >
                Pending ({pending.length})
              </span>
              {pending.map((t) => (
                <TaskRow key={t.id} task={t} />
              ))}
            </div>
          )}

          {done.length > 0 && (
            <div className="flex flex-col gap-[8px]">
              <span
                className="text-[12px] font-[450] uppercase tracking-[0.05em]"
                style={{ color: "var(--fg-secondary,#A8A29A)" }}
              >
                History ({done.length})
              </span>
              {done.map((t) => (
                <TaskRow key={t.id} task={t} />
              ))}
            </div>
          )}
        </>
      )}
    </div>
  );
}
