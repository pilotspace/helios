/**
 * TodoItem — individual task row in the right-rail todo panel.
 *
 * AGT-06: Renders a single ToolCallEntry from a PhaseGroup with:
 * - State icon + shape + color (colorblind-safe per SET-09 — shape is primary encoding)
 * - Expandable tool-call trace showing arguments and result
 * - AGT-16: Error items auto-expand on render
 *
 * Accessibility:
 * - role="listitem" per UI-SPEC §4
 * - aria-label="{tool name}: {state}"
 *
 * @module
 */
import { useCallback } from "react";
import {
  Circle,
  Loader2,
  CheckCircle2,
  XCircle,
  ChevronDown,
} from "lucide-react";
import type { ToolCallEntry, PhaseState } from "../../types/agent";
import { useAgentStore } from "../../stores/agent-store";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface TodoItemProps {
  /** The tool call entry to render. */
  entry: ToolCallEntry;
  /** The state of the parent phase group. */
  phaseState: PhaseState;
  /** ID of the parent phase group (for store mutations). */
  phaseGroupId: string;
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Derive the visual state from the tool call entry and parent phase state. */
function deriveItemState(
  entry: ToolCallEntry,
  phaseState: PhaseState,
): "pending" | "in-progress" | "complete" | "error" {
  if (entry.status === "error") return "error";
  if (entry.status === "done") return "complete";
  if (entry.status === "running") return "in-progress";
  // Pending: no status signal yet — phase not yet active
  if (phaseState === "error") return "error";
  if (phaseState === "complete") return "complete";
  return "pending";
}

// ---------------------------------------------------------------------------
// Sub-components
// ---------------------------------------------------------------------------

/** State icon with shape + color encoding for colorblind safety (SET-09). */
function StateIcon({
  state,
}: {
  state: "pending" | "in-progress" | "complete" | "error";
}) {
  switch (state) {
    case "pending":
      return (
        <Circle
          size={14}
          aria-hidden="true"
          style={{ color: "var(--color-fg-tertiary)", flexShrink: 0 }}
        />
      );
    case "in-progress":
      return (
        <Loader2
          size={14}
          aria-hidden="true"
          className="animate-spin"
          style={{ color: "var(--color-accent)", flexShrink: 0 }}
        />
      );
    case "complete":
      return (
        <CheckCircle2
          size={14}
          aria-hidden="true"
          style={{ color: "#5FB580", flexShrink: 0 }}
        />
      );
    case "error":
      return (
        <XCircle
          size={14}
          aria-hidden="true"
          style={{ color: "#D96565", flexShrink: 0 }}
        />
      );
  }
}

// ---------------------------------------------------------------------------
// Main component
// ---------------------------------------------------------------------------

/**
 * Individual todo task row with state icon, label, and expandable tool trace.
 */
export function TodoItem({ entry, phaseState, phaseGroupId }: TodoItemProps) {
  const updateToolCall = useAgentStore((s) => s.updateToolCall);
  const itemState = deriveItemState(entry, phaseState);

  const handleToggleExpand = useCallback(() => {
    updateToolCall(phaseGroupId, entry.callId, {
      expanded: !entry.expanded,
    });
  }, [phaseGroupId, entry.callId, entry.expanded, updateToolCall]);

  // Label color: --fg-primary for active (in-progress/error), --fg-secondary for others
  const labelColor =
    itemState === "in-progress" || itemState === "error"
      ? "var(--color-fg-primary)"
      : "var(--color-fg-secondary)";

  return (
    <li
      role="listitem"
      aria-label={`${entry.toolName}: ${itemState}`}
      style={{ listStyle: "none" }}
    >
      {/* Task row — 32px height, 8px left / 12px right padding */}
      <button
        type="button"
        onClick={handleToggleExpand}
        className="w-full flex items-center gap-2 cursor-pointer group"
        style={{
          height: "32px",
          paddingLeft: "8px",
          paddingRight: "12px",
          background: "transparent",
          border: "none",
          textAlign: "left",
        }}
      >
        <StateIcon state={itemState} />

        {/* Tool name label — 14px UI default */}
        <span
          className="flex-1 truncate font-sans text-ui-small"
          style={{ color: labelColor, fontSize: "14px" }}
        >
          {entry.toolName}
        </span>

        {/* Expand chevron */}
        <ChevronDown
          size={12}
          aria-hidden="true"
          className="transition-transform duration-200"
          style={{
            color: "var(--color-fg-tertiary)",
            transform: entry.expanded ? "rotate(180deg)" : "rotate(0deg)",
            flexShrink: 0,
          }}
        />
      </button>

      {/* Expanded trace: tool arguments + result */}
      {entry.expanded && (
        <div
          style={{
            marginLeft: "8px",
            marginRight: "12px",
            marginBottom: "4px",
            borderRadius: "6px",
            overflow: "hidden",
          }}
        >
          {/* Input preview */}
          <pre
            className="font-mono"
            style={{
              fontSize: "11px",
              lineHeight: "1.4",
              color: "var(--color-fg-secondary)",
              background: "var(--color-bg-deep)",
              padding: "8px",
              borderRadius: "6px",
              overflowX: "auto",
              whiteSpace: "pre-wrap",
              wordBreak: "break-all",
              margin: 0,
            }}
          >
            {entry.inputPreview || "(no arguments)"}
          </pre>

          {/* Summary / result (when available) */}
          {entry.summary && (
            <pre
              className="font-mono"
              style={{
                fontSize: "11px",
                lineHeight: "1.4",
                color:
                  itemState === "error" ? "#D96565" : "var(--color-fg-secondary)",
                background: "var(--color-bg-deep)",
                padding: "8px",
                borderRadius: "6px",
                overflowX: "auto",
                whiteSpace: "pre-wrap",
                wordBreak: "break-all",
                marginTop: "2px",
                margin: 0,
              }}
            >
              {entry.summary}
            </pre>
          )}
        </div>
      )}
    </li>
  );
}
