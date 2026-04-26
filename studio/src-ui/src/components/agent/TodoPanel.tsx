/**
 * TodoPanel — right-rail panel showing agent task progress (AGT-06).
 *
 * Position: right-rail, 280px wide when artifact pane is closed.
 * When artifact pane is open: collapses to 32px icon-rail.
 *
 * State derives from agent-store phaseGroups:
 * - Each PhaseGroup becomes a section header
 * - Each ToolCallEntry within a PhaseGroup becomes a TodoItem row
 *
 * T-10-18 mitigation: when total tool calls across all groups exceeds 50,
 * uses @tanstack/react-virtual for efficient rendering.
 *
 * Inline coaching toast (first agent run, localStorage-persisted).
 *
 * Accessibility:
 * - role="list" on the tasks container
 * - role="listitem" on each TodoItem (delegated to TodoItem component)
 * - aria-label on the panel
 *
 * Motion: slide from right 300ms easeOutQuint (UI-SPEC motion contract).
 *
 * @module
 */
import { useEffect, useRef, useState, useCallback } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { ScrollArea } from "../ui/scroll-area";
import { TodoItem } from "./TodoItem";
import { useAgentStore } from "../../stores/agent-store";
import type { PhaseGroup, ToolCallEntry, PhaseState } from "../../types/agent";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/** LocalStorage key for coaching toast dismissal (persisted per PRD §8.5). */
const COACHING_TOAST_KEY = "helios.todoPanel.coachingDismissed";

/** Threshold above which virtual rendering is activated (T-10-18). */
const VIRTUALIZE_THRESHOLD = 50;

/** Coaching toast auto-dismiss duration in milliseconds. */
const COACHING_TOAST_DURATION_MS = 8000;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

export interface TodoPanelProps {
  /**
   * When true, the panel collapses to 32px icon-rail mode.
   * Set to `paneVisible` from artifact-store to collapse when artifact pane opens.
   */
  collapsed?: boolean;
}

// ---------------------------------------------------------------------------
// Flat list row types for virtualizer
// ---------------------------------------------------------------------------

/** Row representing a phase group header. */
interface HeaderRow {
  type: "header";
  group: PhaseGroup;
}

/** Row representing a tool call item. */
interface ItemRow {
  type: "item";
  entry: ToolCallEntry;
  phaseState: PhaseState;
  phaseGroupId: string;
}

type Row = HeaderRow | ItemRow;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/**
 * Flatten phase groups into a linear row list for the virtualizer.
 * Headers are interleaved with their items.
 */
function flattenGroups(groups: PhaseGroup[]): Row[] {
  const rows: Row[] = [];
  for (const group of groups) {
    rows.push({ type: "header", group });
    for (const entry of group.toolCalls) {
      rows.push({
        type: "item",
        entry,
        phaseState: group.state,
        phaseGroupId: group.id,
      });
    }
  }
  return rows;
}

// ---------------------------------------------------------------------------
// Icon-rail: collapsed state showing state icons only
// ---------------------------------------------------------------------------

function CollapsedIconRail({
  groups,
}: {
  groups: PhaseGroup[];
}) {
  // Show the most recent 4 phase state icons in the icon rail
  const recent = groups.slice(-4);

  return (
    <div
      aria-label="Agent tasks (collapsed)"
      style={{
        width: "32px",
        background: "var(--color-bg-deep)",
        borderLeft: "1px solid var(--color-border-subtle)",
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        paddingTop: "8px",
        gap: "8px",
        flexShrink: 0,
      }}
    >
      {recent.map((group) => {
        const color =
          group.state === "complete"
            ? "#5FB580"
            : group.state === "error"
              ? "#D96565"
              : "var(--color-accent)";
        return (
          <div
            key={group.id}
            title={group.displayName}
            style={{
              width: "8px",
              height: "8px",
              borderRadius: "50%",
              background: color,
              flexShrink: 0,
            }}
          />
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Coaching toast
// ---------------------------------------------------------------------------

function CoachingToast({ onDismiss }: { onDismiss: () => void }) {
  return (
    <div
      role="status"
      aria-live="polite"
      style={{
        margin: "8px",
        padding: "10px 12px",
        borderRadius: "8px",
        border: "1px solid var(--color-border-subtle)",
        background: "var(--color-bg-raised)",
        fontSize: "13px",
        lineHeight: "1.5",
        color: "var(--color-fg-tertiary)",
        fontFamily: "var(--font-sans)",
      }}
    >
      <p style={{ margin: 0 }}>
        Helios is running a plan — you can keep chatting or close this tab;
        we&#x2019;ll notify you when it&#x2019;s done.
      </p>
      <button
        type="button"
        onClick={onDismiss}
        style={{
          marginTop: "6px",
          fontSize: "11px",
          color: "var(--color-fg-tertiary)",
          background: "transparent",
          border: "none",
          cursor: "pointer",
          padding: 0,
          textDecoration: "underline",
        }}
      >
        Dismiss
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Virtual row renderer
// ---------------------------------------------------------------------------

function VirtualRows({ rows }: { rows: Row[] }) {
  const parentRef = useRef<HTMLDivElement>(null);

  const virtualizer = useVirtualizer({
    count: rows.length,
    getScrollElement: () => parentRef.current,
    estimateSize: (index) => {
      const row = rows[index];
      if (!row) return 32;
      if (row.type === "header") return 32;
      // expanded items: estimate 32 + 80px for trace
      if (row.type === "item" && row.entry.expanded) return 112;
      return 32;
    },
    overscan: 5,
  });

  return (
    <div ref={parentRef} style={{ overflow: "auto", flex: 1 }}>
      <ul
        role="list"
        style={{
          height: `${virtualizer.getTotalSize()}px`,
          position: "relative",
          margin: 0,
          padding: 0,
          listStyle: "none",
        }}
      >
        {virtualizer.getVirtualItems().map((virtualItem) => {
          const row = rows[virtualItem.index];
          if (!row) return null;

          return (
            <div
              key={virtualItem.key}
              style={{
                position: "absolute",
                top: 0,
                left: 0,
                width: "100%",
                transform: `translateY(${virtualItem.start}px)`,
              }}
            >
              {row.type === "header" ? (
                <PhaseGroupHeader group={row.group} />
              ) : (
                <TodoItem
                  entry={row.entry}
                  phaseState={row.phaseState}
                  phaseGroupId={row.phaseGroupId}
                />
              )}
            </div>
          );
        })}
      </ul>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Non-virtual row renderer (for <= VIRTUALIZE_THRESHOLD total items)
// ---------------------------------------------------------------------------

function StaticRows({ rows }: { rows: Row[] }) {
  return (
    <ul
      role="list"
      style={{ margin: 0, padding: 0, listStyle: "none" }}
    >
      {rows.map((row, idx) => {
        if (row.type === "header") {
          return <PhaseGroupHeader key={`h-${row.group.id}`} group={row.group} />;
        }
        return (
          <TodoItem
            key={`i-${row.phaseGroupId}-${row.entry.callId}-${idx}`}
            entry={row.entry}
            phaseState={row.phaseState}
            phaseGroupId={row.phaseGroupId}
          />
        );
      })}
    </ul>
  );
}

// ---------------------------------------------------------------------------
// Phase group header
// ---------------------------------------------------------------------------

function PhaseGroupHeader({ group }: { group: PhaseGroup }) {
  const count = group.toolCalls.length;
  const noun = count === 1 ? group.nounSingular : group.nounPlural;

  return (
    <li
      role="listitem"
      style={{
        height: "24px",
        display: "flex",
        alignItems: "center",
        paddingLeft: "8px",
        paddingRight: "8px",
        marginTop: "8px",
        listStyle: "none",
      }}
    >
      <span
        style={{
          fontSize: "11px",
          fontFamily: "var(--font-sans)",
          textTransform: "uppercase",
          letterSpacing: "0.04em",
          color: "var(--color-fg-tertiary)",
          fontWeight: 450,
        }}
      >
        {group.displayName}
        {count > 0 && (
          <span
            style={{
              fontFamily: "var(--font-mono)",
              marginLeft: "4px",
              color: "var(--color-fg-secondary)",
            }}
          >
            · {count} {noun}
          </span>
        )}
      </span>
    </li>
  );
}

// ---------------------------------------------------------------------------
// Empty state
// ---------------------------------------------------------------------------

function EmptyState() {
  return (
    <div
      style={{
        flex: 1,
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        padding: "24px",
        textAlign: "center",
      }}
    >
      <p
        style={{
          fontSize: "14px",
          color: "var(--color-fg-tertiary)",
          fontFamily: "var(--font-sans)",
          lineHeight: 1.45,
          margin: 0,
        }}
      >
        <strong style={{ display: "block", marginBottom: "4px" }}>
          No active agent.
        </strong>
        Run /plan or send a long-running task to see progress here.
      </p>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main component
// ---------------------------------------------------------------------------

/**
 * Right-rail todo panel driven by agent-store phase events.
 *
 * - 280px wide when collapsed=false (artifact pane closed)
 * - 32px icon-rail when collapsed=true (artifact pane open)
 * - Empty state when no phase groups and agent not running
 */
export function TodoPanel({ collapsed = false }: TodoPanelProps) {
  const phaseGroups = useAgentStore((s) => s.phaseGroups);
  const agentRunning = useAgentStore((s) => s.agentRunning);

  // Coaching toast: shown first time agent runs, auto-dismissed after 8s or on task change
  const [showCoaching, setShowCoaching] = useState(() => {
    try {
      return !localStorage.getItem(COACHING_TOAST_KEY) && agentRunning;
    } catch {
      return false;
    }
  });

  const dismissCoaching = useCallback(() => {
    setShowCoaching(false);
    try {
      localStorage.setItem(COACHING_TOAST_KEY, "1");
    } catch {
      // localStorage may not be available; fail silently
    }
  }, []);

  // Show coaching toast when agent first starts (first ever run only)
  useEffect(() => {
    if (!agentRunning) return;
    try {
      if (!localStorage.getItem(COACHING_TOAST_KEY)) {
        setShowCoaching(true);
      }
    } catch {
      // localStorage unavailable
    }
  }, [agentRunning]);

  // Auto-dismiss coaching toast after 8s
  useEffect(() => {
    if (!showCoaching) return;
    const timer = setTimeout(dismissCoaching, COACHING_TOAST_DURATION_MS);
    return () => clearTimeout(timer);
  }, [showCoaching, dismissCoaching]);

  // Dismiss coaching on first task state change
  useEffect(() => {
    if (phaseGroups.length > 0) {
      dismissCoaching();
    }
  }, [phaseGroups.length, dismissCoaching]);

  // Collapsed icon-rail mode
  if (collapsed) {
    return <CollapsedIconRail groups={phaseGroups} />;
  }

  // Flatten groups into rows
  const rows = flattenGroups(phaseGroups);
  const totalItems = rows.filter((r) => r.type === "item").length;
  const useVirtual = totalItems > VIRTUALIZE_THRESHOLD;

  const hasContent = phaseGroups.length > 0;

  return (
    <div
      aria-label="Agent tasks"
      style={{
        width: "280px",
        flexShrink: 0,
        display: "flex",
        flexDirection: "column",
        background: "var(--color-bg-deep)",
        borderLeft: "1px solid var(--color-border-subtle)",
        // Motion: slide from right 300ms easeOutQuint (UI-SPEC motion contract)
        transition: "width 300ms cubic-bezier(0.23, 1, 0.32, 1)",
        overflow: "hidden",
      }}
    >
      {/* Panel header — 32px, "Tasks" in 14px/450 */}
      <div
        style={{
          height: "32px",
          display: "flex",
          alignItems: "center",
          paddingLeft: "12px",
          paddingRight: "12px",
          borderBottom: "1px solid var(--color-border-subtle)",
          flexShrink: 0,
        }}
      >
        <span
          style={{
            fontSize: "14px",
            fontFamily: "var(--font-sans)",
            fontWeight: 450,
            color: "var(--color-fg-primary)",
          }}
        >
          Tasks
        </span>
      </div>

      {/* Coaching toast (first agent run only) */}
      {showCoaching && <CoachingToast onDismiss={dismissCoaching} />}

      {/* Content area */}
      {!hasContent ? (
        <EmptyState />
      ) : useVirtual ? (
        /* T-10-18: virtualized rendering for > 50 items */
        <VirtualRows rows={rows} />
      ) : (
        /* Standard ScrollArea for smaller lists */
        <ScrollArea className="flex-1">
          <StaticRows rows={rows} />
        </ScrollArea>
      )}
    </div>
  );
}
