import { useEffect, useState } from "react";
import {
  Clock,
  Trash2,
  CheckCircle2,
  XCircle,
  Loader2,
  Play,
  Plus,
  RefreshCw,
} from "lucide-react";
import { useScheduleStore } from "../../stores/schedule-store";
import { useRecurringScheduleStore } from "../../stores/recurring-schedule-store";
import type { ScheduledTask, ScheduleStatus } from "../../stores/schedule-store";
import type { RecurringScheduleEntry } from "../../stores/recurring-schedule-store";

// ---------------------------------------------------------------------------
// One-shot task row (existing)
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Recurring schedule row (T6)
// ---------------------------------------------------------------------------

function RecurringRow({ entry }: { entry: RecurringScheduleEntry }) {
  const cancelRecurring = useRecurringScheduleStore((s) => s.cancel);
  const runNow = useRecurringScheduleStore((s) => s.runNow);
  const [running, setRunning] = useState(false);

  async function handleRunNow() {
    setRunning(true);
    try {
      await runNow(entry.id);
    } finally {
      setRunning(false);
    }
  }

  return (
    <div
      className="flex items-start gap-[10px] rounded-[8px] px-[12px] py-[10px]"
      style={{
        backgroundColor: "var(--bg-raised,#24211E)",
        border: "1px solid var(--border-subtle,#2A2724)",
        opacity: entry.enabled ? 1 : 0.55,
      }}
    >
      <div className="mt-[2px] shrink-0">
        <RefreshCw size={14} style={{ color: entry.enabled ? "var(--accent,#E8833A)" : "var(--fg-tertiary,#6E6963)" }} />
      </div>
      <div className="flex-1 min-w-0">
        <p
          className="text-[13px] leading-[1.5] truncate"
          style={{ color: "var(--fg-primary,#F5F1EB)" }}
        >
          {entry.prompt}
        </p>
        <p
          className="text-[11px] leading-[1.4] mt-[2px] font-mono"
          style={{ color: "var(--fg-tertiary,#6E6963)" }}
        >
          {entry.cron}
          {entry.last_fired != null && entry.last_fired > 0
            ? ` · last: ${formatTime(entry.last_fired)}`
            : ""}
          {entry.last_result ? ` · ${entry.last_result}` : ""}
        </p>
      </div>
      {/* Run now button */}
      <button
        onClick={() => void handleRunNow()}
        disabled={running}
        className="shrink-0 mt-[2px] rounded-[4px] p-[4px] hover:bg-[var(--bg-deep,#0D0C0B)] transition-colors disabled:opacity-50"
        aria-label={`Run now: ${entry.prompt}`}
        title="Run now"
      >
        {running
          ? <Loader2 size={12} className="animate-spin" style={{ color: "var(--accent,#E8833A)" }} />
          : <Play size={12} style={{ color: "var(--fg-secondary,#A8A29A)" }} />}
      </button>
      {/* Delete button */}
      <button
        onClick={() => void cancelRecurring(entry.id)}
        className="shrink-0 mt-[2px] rounded-[4px] p-[4px] hover:bg-[var(--bg-deep,#0D0C0B)] transition-colors"
        aria-label={`Delete recurring schedule: ${entry.prompt}`}
      >
        <Trash2 size={12} style={{ color: "var(--fg-tertiary,#6E6963)" }} />
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Add recurring schedule form
// ---------------------------------------------------------------------------

function AddRecurringForm({ onClose }: { onClose: () => void }) {
  const addRecurring = useRecurringScheduleStore((s) => s.add);
  const [prompt, setPrompt] = useState("");
  const [cron, setCron] = useState("0 9 * * 1-5");
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  async function handleSubmit(e: React.FormEvent) {
    e.preventDefault();
    setError(null);
    setSaving(true);
    try {
      await addRecurring(prompt.trim(), cron.trim());
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  }

  return (
    <form
      onSubmit={(e) => void handleSubmit(e)}
      className="flex flex-col gap-[12px] rounded-[10px] p-[14px]"
      style={{
        backgroundColor: "var(--bg-raised,#24211E)",
        border: "1px solid var(--border-subtle,#2A2724)",
      }}
    >
      <p className="text-[13px] font-medium" style={{ color: "var(--fg-primary,#F5F1EB)" }}>
        New recurring schedule
      </p>

      <div className="flex flex-col gap-[4px]">
        <label className="text-[11px]" style={{ color: "var(--fg-secondary,#A8A29A)" }}>
          Prompt
        </label>
        <input
          value={prompt}
          onChange={(e) => setPrompt(e.target.value)}
          placeholder="e.g. run all tests and report failures"
          required
          className="w-full rounded-[6px] px-[10px] py-[6px] text-[13px] bg-[var(--bg-deep,#0D0C0B)] outline-none"
          style={{
            color: "var(--fg-primary,#F5F1EB)",
            border: "1px solid var(--border-subtle,#2A2724)",
          }}
        />
      </div>

      <div className="flex flex-col gap-[4px]">
        <label className="text-[11px]" style={{ color: "var(--fg-secondary,#A8A29A)" }}>
          Cron expression
        </label>
        <input
          value={cron}
          onChange={(e) => setCron(e.target.value)}
          placeholder="0 9 * * 1-5"
          required
          className="w-full rounded-[6px] px-[10px] py-[6px] text-[13px] font-mono bg-[var(--bg-deep,#0D0C0B)] outline-none"
          style={{
            color: "var(--fg-primary,#F5F1EB)",
            border: "1px solid var(--border-subtle,#2A2724)",
          }}
        />
        <p className="text-[11px]" style={{ color: "var(--fg-tertiary,#6E6963)" }}>
          5-field: min hour dom month dow. Aliases: @daily @weekly @hourly @monthly
        </p>
      </div>

      {error && (
        <p className="text-[12px]" style={{ color: "#D96565" }}>{error}</p>
      )}

      <div className="flex items-center gap-[8px] justify-end">
        <button
          type="button"
          onClick={onClose}
          className="rounded-[6px] px-[10px] py-[4px] text-[12px] hover:bg-[var(--bg-deep,#0D0C0B)] transition-colors"
          style={{ color: "var(--fg-secondary,#A8A29A)" }}
        >
          Cancel
        </button>
        <button
          type="submit"
          disabled={saving || !prompt.trim() || !cron.trim()}
          className="rounded-[6px] px-[12px] py-[4px] text-[12px] font-medium transition-colors disabled:opacity-50"
          style={{
            backgroundColor: "var(--accent,#E8833A)",
            color: "#fff",
          }}
        >
          {saving ? "Saving…" : "Add schedule"}
        </button>
      </div>
    </form>
  );
}

// ---------------------------------------------------------------------------
// Main panel
// ---------------------------------------------------------------------------

export function SchedulePanel() {
  // One-shot tasks
  const tasks = useScheduleStore((s) => s.tasks);
  const clearCompleted = useScheduleStore((s) => s.clearCompleted);
  const refresh = useScheduleStore((s) => s.refresh);

  // Recurring schedules
  const recurringEntries = useRecurringScheduleStore((s) => s.entries);
  const refreshRecurring = useRecurringScheduleStore((s) => s.refresh);

  const [showAddForm, setShowAddForm] = useState(false);

  useEffect(() => {
    void refresh();
    void refreshRecurring();
  }, [refresh, refreshRecurring]);

  const pending = tasks.filter((t) => t.status === "pending" || t.status === "running");
  const done = tasks.filter((t) => t.status === "completed" || t.status === "failed");

  return (
    <div className="flex flex-col gap-[24px]">
      {/* Header */}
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

      {/* How-to hint */}
      <p
        className="text-[13px] leading-[1.5]"
        style={{ color: "var(--fg-secondary,#A8A29A)" }}
      >
        Schedule recurring tasks with{" "}
        <code
          className="text-[12px] px-[4px] py-[1px] rounded-[4px]"
          style={{ backgroundColor: "var(--bg-raised,#24211E)" }}
        >
          /schedule run &lt;prompt&gt; every &lt;cron&gt;
        </code>{" "}
        in the composer, or add one below.
      </p>

      {/* ---- Recurring schedules section ---- */}
      <div className="flex flex-col gap-[12px]">
        <div className="flex items-center justify-between">
          <span
            className="text-[12px] font-[450] uppercase tracking-[0.05em]"
            style={{ color: "var(--fg-secondary,#A8A29A)" }}
          >
            Recurring ({recurringEntries.length})
          </span>
          <button
            onClick={() => setShowAddForm((v) => !v)}
            className="flex items-center gap-[4px] rounded-[6px] px-[8px] py-[3px] text-[12px] hover:bg-[var(--bg-raised,#24211E)] transition-colors"
            style={{
              color: "var(--fg-secondary,#A8A29A)",
              border: "1px solid var(--border-subtle,#2A2724)",
            }}
          >
            <Plus size={12} />
            Add
          </button>
        </div>

        {showAddForm && (
          <AddRecurringForm onClose={() => setShowAddForm(false)} />
        )}

        {recurringEntries.length === 0 && !showAddForm ? (
          <div
            className="flex flex-col items-center gap-[12px] py-[24px] rounded-[12px] border border-[var(--border-subtle,#2A2724)]"
            style={{ backgroundColor: "var(--bg-raised,#24211E)" }}
          >
            <RefreshCw size={20} style={{ color: "var(--fg-tertiary,#6E6963)" }} />
            <p className="text-[13px]" style={{ color: "var(--fg-tertiary,#6E6963)" }}>
              No recurring schedules yet.
            </p>
          </div>
        ) : (
          recurringEntries.map((e) => <RecurringRow key={e.id} entry={e} />)
        )}
      </div>

      {/* ---- One-shot tasks section ---- */}
      <div className="flex flex-col gap-[12px]">
        <span
          className="text-[12px] font-[450] uppercase tracking-[0.05em]"
          style={{ color: "var(--fg-secondary,#A8A29A)" }}
        >
          One-shot tasks
        </span>

        {tasks.length === 0 ? (
          <div
            className="flex flex-col items-center gap-[12px] py-[24px] rounded-[12px] border border-[var(--border-subtle,#2A2724)]"
            style={{ backgroundColor: "var(--bg-raised,#24211E)" }}
          >
            <Clock size={20} style={{ color: "var(--fg-tertiary,#6E6963)" }} />
            <p className="text-[13px]" style={{ color: "var(--fg-tertiary,#6E6963)" }}>
              No scheduled tasks yet.
            </p>
          </div>
        ) : (
          <>
            {pending.length > 0 && (
              <div className="flex flex-col gap-[8px]">
                <span
                  className="text-[11px]"
                  style={{ color: "var(--fg-tertiary,#6E6963)" }}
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
                  className="text-[11px]"
                  style={{ color: "var(--fg-tertiary,#6E6963)" }}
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
    </div>
  );
}
