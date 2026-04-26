/**
 * GlobalMemoryToggle -- settings toggle for cross-project global memory.
 *
 * Per UI-SPEC Component 8 (MEM-S01):
 * - Section header: "Global" in 12px/450 uppercase, --fg-secondary
 * - Toggle: shadcn Switch, label "Enable global memory (shared across all projects)"
 * - Default: OFF
 * - Warning text when ON: "Global memory is readable by all your projects."
 *   in 12px/450, --warning color
 *
 * Copywriting contract:
 * - Label: "Enable global memory (shared across all projects)"
 * - Warning: "Global memory is readable by all your projects."
 */
import { useId } from "react";
import { Switch } from "@/components/ui/switch";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface GlobalMemoryToggleProps {
  /** Whether global memory is enabled. */
  enabled: boolean;
  /** Callback when toggle changes. */
  onToggle: (enabled: boolean) => void;
  /**
   * When true, the toggle is rendered but non-interactive (e.g. while
   * loading initial state from IPC or when no projectId is available).
   */
  disabled?: boolean;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function GlobalMemoryToggle({
  enabled,
  onToggle,
  disabled = false,
}: GlobalMemoryToggleProps) {
  const switchId = useId();

  return (
    <div className="flex flex-col gap-[12px]">
      {/* Section header */}
      <span
        style={{
          fontSize: "12px",
          fontWeight: 450,
          lineHeight: 1.4,
          letterSpacing: "0.04em",
          textTransform: "uppercase",
          color: "var(--color-fg-secondary)",
        }}
      >
        Global
      </span>

      {/* Toggle row */}
      <div className="flex items-center gap-[12px]">
        <Switch
          id={switchId}
          checked={enabled}
          onCheckedChange={onToggle}
          disabled={disabled}
          aria-label="Enable global memory"
        />
        <label
          htmlFor={switchId}
          style={{
            fontSize: "13px",
            fontWeight: 450,
            lineHeight: 1.45,
            color: "var(--color-fg-primary)",
            cursor: "pointer",
          }}
        >
          Enable global memory (shared across all projects)
        </label>
      </div>

      {/* Warning text when enabled */}
      {enabled && (
        <span
          style={{
            fontSize: "12px",
            fontWeight: 450,
            lineHeight: 1.4,
            letterSpacing: "0.005em",
            color: "var(--color-warning)",
          }}
        >
          Global memory is readable by all your projects.
        </span>
      )}
    </div>
  );
}
