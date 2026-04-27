/**
 * TerminalPanel — integrated terminal-style output viewer.
 *
 * Displays tool execution output in a monospace scrolling panel,
 * matching the integrated terminal experience in Codex Desktop
 * and Claude Code Desktop.
 *
 * Reads tool calls from agent-store phase groups and renders them
 * as a chronological execution log with status indicators.
 *
 * GAP-A3 competitive gap closure.
 */

import { useRef, useEffect } from "react";
import { Terminal, X, Maximize2, Minimize2 } from "lucide-react";
import { useAgentStore } from "../../stores/agent-store";
import type { ToolCallEntry } from "../../types/agent";

interface TerminalPanelProps {
  open: boolean;
  onClose: () => void;
  expanded?: boolean;
  onToggleExpand?: () => void;
}

function statusSymbol(status: ToolCallEntry["status"]): string {
  switch (status) {
    case "running":
      return "○"; // ○
    case "done":
      return "✓"; // ✓
    case "error":
      return "✗"; // ✗
  }
}

function statusColor(status: ToolCallEntry["status"]): string {
  switch (status) {
    case "running":
      return "var(--warning, #E0B050)";
    case "done":
      return "var(--success, #5FB580)";
    case "error":
      return "var(--error, #D96565)";
  }
}

export function TerminalPanel({
  open,
  onClose,
  expanded = false,
  onToggleExpand,
}: TerminalPanelProps) {
  const phaseGroups = useAgentStore((s) => s.phaseGroups);
  const scrollRef = useRef<HTMLDivElement>(null);

  const allCalls: ToolCallEntry[] = phaseGroups.flatMap((g) => g.toolCalls);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [allCalls.length]);

  if (!open) return null;

  return (
    <div
      className="flex flex-col"
      style={{
        height: expanded ? "50%" : "200px",
        minHeight: "120px",
        borderTop: "1px solid var(--color-border-subtle)",
        background: "var(--bg-deep, #0D0C0B)",
        transition: "height 200ms ease",
      }}
      role="region"
      aria-label="Terminal output"
    >
      {/* Header bar */}
      <div
        className="flex items-center gap-2 px-3 shrink-0"
        style={{
          height: "32px",
          borderBottom: "1px solid var(--color-border-subtle)",
          background: "var(--color-bg-panel)",
        }}
      >
        <Terminal size={12} style={{ color: "var(--color-fg-secondary)" }} />
        <span
          className="flex-1 font-mono"
          style={{ fontSize: "11px", color: "var(--color-fg-secondary)" }}
        >
          Terminal
        </span>
        <span
          className="font-mono"
          style={{ fontSize: "10px", color: "var(--color-fg-tertiary)" }}
        >
          {allCalls.length} calls
        </span>
        {onToggleExpand && (
          <button
            onClick={onToggleExpand}
            className="flex items-center justify-center w-5 h-5 rounded hover:bg-[var(--color-bg-raised)]"
            aria-label={expanded ? "Minimize terminal" : "Maximize terminal"}
          >
            {expanded ? (
              <Minimize2
                size={12}
                style={{ color: "var(--color-fg-tertiary)" }}
              />
            ) : (
              <Maximize2
                size={12}
                style={{ color: "var(--color-fg-tertiary)" }}
              />
            )}
          </button>
        )}
        <button
          onClick={onClose}
          className="flex items-center justify-center w-5 h-5 rounded hover:bg-[var(--color-bg-raised)]"
          aria-label="Close terminal"
        >
          <X size={12} style={{ color: "var(--color-fg-tertiary)" }} />
        </button>
      </div>

      {/* Scrolling output */}
      <div
        ref={scrollRef}
        className="flex-1 overflow-y-auto px-3 py-2"
        style={{ fontFamily: "var(--font-mono)", fontSize: "12px" }}
      >
        {allCalls.length === 0 ? (
          <div style={{ color: "var(--color-fg-tertiary)" }}>
            No tool executions yet.
          </div>
        ) : (
          allCalls.map((call) => (
            <div
              key={call.callId}
              className="flex gap-2 py-[2px]"
              style={{ lineHeight: 1.6 }}
            >
              <span style={{ color: statusColor(call.status), width: "12px" }}>
                {statusSymbol(call.status)}
              </span>
              <span style={{ color: "var(--fg-secondary)" }}>{call.toolName}</span>
              {call.inputPreview && (
                <span
                  className="truncate"
                  style={{ color: "var(--fg-tertiary)", maxWidth: "400px" }}
                >
                  {call.inputPreview}
                </span>
              )}
              {call.summary && call.status !== "running" && (
                <span
                  className="truncate"
                  style={{
                    color:
                      call.status === "error" ? "var(--error)" : "var(--fg-tertiary)",
                    maxWidth: "300px",
                    marginLeft: "auto",
                  }}
                >
                  {call.summary}
                </span>
              )}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
