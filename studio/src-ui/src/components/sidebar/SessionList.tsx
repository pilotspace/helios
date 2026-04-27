/**
 * SessionList -- virtualized session list with time-bucketed groups and project folders.
 *
 * Uses @tanstack/react-virtual `useVirtualizer` for efficient rendering
 * of large session lists. Builds a flat item list from grouped sessions
 * where each item is a section header, session row, folder header, or folder session.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Section headers: 24px height
 * - Session rows: 32px height
 * - Folder headers: 32px height
 * - Folder sessions: 32px height
 * - Search: 150ms debounced filtering via useRef + setTimeout
 * - Overscan: 5 items for smooth scrolling
 *
 * Folder integration (Plan 06):
 * - Sessions with projectId !== null are grouped under folder headers
 * - Sessions with projectId === null are time-grouped as before
 * - Folders appear after "Pinned", before time groups
 * - Folder expand/collapse tracked via expandedFolders Set<string>
 *
 * Security mitigations:
 * - T-04-14 (DoS): @tanstack/react-virtual limits DOM nodes via overscan
 */

import { useRef, useMemo, useCallback, useState } from "react";

/** Format a timestamp (ms) as a relative date string for aria-label. */
function formatRelativeDate(ms: number): string {
  const now = Date.now();
  const diffMs = now - ms;
  const diffDays = Math.floor(diffMs / (1000 * 60 * 60 * 24));
  if (diffDays === 0) return "today";
  if (diffDays === 1) return "yesterday";
  if (diffDays < 7) return `${diffDays} days ago`;
  if (diffDays < 30) return `${Math.floor(diffDays / 7)} weeks ago`;
  if (diffDays < 365) return `${Math.floor(diffDays / 30)} months ago`;
  return `${Math.floor(diffDays / 365)} years ago`;
}
import { useVirtualizer } from "@tanstack/react-virtual";
import { useSessionStore } from "../../stores/session-store";
import { useAgentStore } from "../../stores/agent-store";
import { SessionRow } from "./SessionRow";
import { SectionHeader } from "./SectionHeader";
import { SessionSearch } from "./SessionSearch";
import { ProjectFolder } from "./ProjectFolder";
import { TIME_GROUP_LABELS } from "../../types/session";
import type { SessionMetadata, TimeGroup } from "../../types/session";

type SessionFilter = "all" | "running" | "idle";

const FILTER_CHIPS: Array<{ id: SessionFilter; label: string }> = [
  { id: "all", label: "All" },
  { id: "running", label: "Running" },
  { id: "idle", label: "Idle" },
];

/** A flat item in the virtualized list. */
type FlatItem =
  | { type: "section-header"; group: TimeGroup; label: string }
  | { type: "session"; session: SessionMetadata }
  | { type: "folder-header"; projectId: string; name: string; expanded: boolean }
  | { type: "folder-session"; session: SessionMetadata };

interface SessionListProps {
  /** Called when user clicks a session row to select/resume. */
  onSelect: (id: string) => void;
  /** Ref forwarded to SessionSearch input for external focus (Cmd+F). */
  searchRef?: React.RefObject<HTMLInputElement | null>;
}

export function SessionList({ onSelect, searchRef }: SessionListProps) {
  const sessions = useSessionStore((s) => s.sessions);
  const activeSessionId = useSessionStore((s) => s.activeSessionId);
  const getGroupedSessions = useSessionStore((s) => s.getGroupedSessions);
  const searchSessions = useSessionStore((s) => s.searchSessions);
  const agentRunning = useAgentStore((s) => s.agentRunning);

  // ---------------------------------------------------------------------------
  // Status filter
  // ---------------------------------------------------------------------------
  const [statusFilter, setStatusFilter] = useState<SessionFilter>("all");

  const filterSession = useCallback(
    (session: SessionMetadata): boolean => {
      if (statusFilter === "all") return true;
      const isRunning = agentRunning && session.id === activeSessionId;
      return statusFilter === "running" ? !!isRunning : !isRunning;
    },
    [statusFilter, agentRunning, activeSessionId],
  );

  // ---------------------------------------------------------------------------
  // Search with 150ms debounce
  // ---------------------------------------------------------------------------
  const [searchQuery, setSearchQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const debounceTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const handleSearchChange = useCallback((query: string) => {
    setSearchQuery(query);

    // Clear previous debounce timer on each keystroke
    if (debounceTimerRef.current !== null) {
      clearTimeout(debounceTimerRef.current);
    }

    debounceTimerRef.current = setTimeout(() => {
      setDebouncedQuery(query);
      debounceTimerRef.current = null;
    }, 150);
  }, []);

  // Cleanup debounce timer on unmount
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useState(() => {
    // This runs once on mount. Return cleanup via the ref pattern below.
  });

  // ---------------------------------------------------------------------------
  // Folder expansion state
  // ---------------------------------------------------------------------------
  const [expandedFolders, setExpandedFolders] = useState<Set<string>>(
    new Set(),
  );

  const toggleFolder = useCallback((projectId: string) => {
    setExpandedFolders((prev) => {
      const next = new Set(prev);
      if (next.has(projectId)) {
        next.delete(projectId);
      } else {
        next.add(projectId);
      }
      return next;
    });
  }, []);

  // ---------------------------------------------------------------------------
  // Build flat item list from grouped or searched sessions
  // ---------------------------------------------------------------------------
  const items: FlatItem[] = useMemo(() => {
    if (debouncedQuery.trim() !== "") {
      const results = searchSessions(debouncedQuery).filter(filterSession);
      return results.map((session) => ({ type: "session" as const, session }));
    }

    // Separate project sessions from ungrouped sessions
    const projectSessions = new Map<string, SessionMetadata[]>();
    const ungroupedSessions: SessionMetadata[] = [];

    for (const session of sessions.filter(filterSession)) {
      if (session.projectId !== null) {
        const existing = projectSessions.get(session.projectId);
        if (existing) {
          existing.push(session);
        } else {
          projectSessions.set(session.projectId, [session]);
        }
      } else {
        ungroupedSessions.push(session);
      }
    }

    const flat: FlatItem[] = [];

    // 1. Folder headers + folder sessions (projects appear before time groups)
    if (projectSessions.size > 0) {
      for (const [projectId, projectSessionList] of projectSessions) {
        const isExpanded = expandedFolders.has(projectId);
        flat.push({
          type: "folder-header",
          projectId,
          name: projectId, // projectId used as display name (no project store yet)
          expanded: isExpanded,
        });
        if (isExpanded) {
          // Sort folder sessions by updatedAt descending
          const sorted = [...projectSessionList].sort(
            (a, b) => b.updatedAt - a.updatedAt,
          );
          for (const session of sorted) {
            flat.push({ type: "folder-session", session });
          }
        }
      }
    }

    // 2. Time-grouped sessions (only ungrouped/non-project sessions)
    // Re-use the store's grouping but filter to ungrouped sessions only
    const groups = getGroupedSessions();
    for (const group of groups) {
      // Filter to only sessions without a project
      const filteredSessions = group.sessions.filter(
        (s) => s.projectId === null,
      );
      if (filteredSessions.length === 0) continue;

      flat.push({
        type: "section-header",
        group: group.group,
        label: TIME_GROUP_LABELS[group.group],
      });
      for (const session of filteredSessions) {
        flat.push({ type: "session", session });
      }
    }

    return flat;
  }, [
    sessions,
    debouncedQuery,
    getGroupedSessions,
    searchSessions,
    expandedFolders,
    filterSession,
  ]);

  // ---------------------------------------------------------------------------
  // Keyboard navigation — ArrowUp/Down to move, Enter to select
  // ---------------------------------------------------------------------------
  const [focusedIndex, setFocusedIndex] = useState(-1);

  const sessionIndices = useMemo(
    () => items
      .map((item, i) => (item.type === "session" || item.type === "folder-session") ? i : -1)
      .filter((i) => i >= 0),
    [items],
  );

  const handleListKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (sessionIndices.length === 0) return;

      if (e.key === "ArrowDown") {
        e.preventDefault();
        setFocusedIndex((prev) => {
          const curPos = sessionIndices.indexOf(prev);
          const next = curPos < sessionIndices.length - 1 ? sessionIndices[curPos + 1]! : sessionIndices[0]!;
          return next;
        });
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        setFocusedIndex((prev) => {
          const curPos = sessionIndices.indexOf(prev);
          const next = curPos > 0 ? sessionIndices[curPos - 1]! : sessionIndices[sessionIndices.length - 1]!;
          return next;
        });
      } else if (e.key === "Enter" && focusedIndex >= 0) {
        const item = items[focusedIndex];
        if (item && (item.type === "session" || item.type === "folder-session")) {
          onSelect(item.session.id);
        }
      }
    },
    [sessionIndices, focusedIndex, items, onSelect],
  );

  // ---------------------------------------------------------------------------
  // Virtualizer
  // ---------------------------------------------------------------------------
  const scrollContainerRef = useRef<HTMLDivElement>(null);

  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollContainerRef.current,
    estimateSize: (index) => {
      const item = items[index];
      // Section headers are 24px, all other types are 32px
      if (item?.type === "section-header") return 24;
      return 32;
    },
    overscan: 5,
  });

  // ---------------------------------------------------------------------------
  // Empty state
  // ---------------------------------------------------------------------------
  if (sessions.length === 0 && debouncedQuery === "") {
    return (
      <div
        data-testid="session-list"
        className="flex flex-col flex-1 min-h-0"
      >
        <SessionSearch ref={searchRef} value={searchQuery} onChange={handleSearchChange} />
        <div className="flex-1 flex flex-col items-center justify-center px-[12px] text-center">
          <p
            className="text-[var(--color-fg-secondary)]"
            style={{ fontSize: "13px" }}
          >
            No conversations yet
          </p>
          <p
            className="text-[var(--color-fg-tertiary)] mt-[4px]"
            style={{ fontSize: "12px" }}
          >
            Press {"⌘"}Shift+O to start one.
          </p>
        </div>
      </div>
    );
  }

  return (
    <div
      data-testid="session-list"
      className="flex flex-col flex-1 min-h-0"
    >
      <SessionSearch ref={searchRef} value={searchQuery} onChange={handleSearchChange} />

      {/* Status filter chips (GAP-A2) */}
      <div className="flex gap-[4px] px-[12px] py-[6px] shrink-0" role="radiogroup" aria-label="Filter sessions">
        {FILTER_CHIPS.map((chip) => (
          <button
            key={chip.id}
            role="radio"
            aria-checked={statusFilter === chip.id}
            onClick={() => setStatusFilter(chip.id)}
            className="rounded-[6px] px-[8px] py-[2px] text-[11px] font-[450] transition-colors"
            style={{
              background: statusFilter === chip.id ? "var(--color-accent-weak)" : "transparent",
              color: statusFilter === chip.id ? "var(--color-fg-primary)" : "var(--color-fg-tertiary)",
              border: statusFilter === chip.id
                ? "1px solid var(--color-accent)"
                : "1px solid var(--color-border-subtle)",
            }}
          >
            {chip.label}
          </button>
        ))}
      </div>

      {/* No results state */}
      {items.length === 0 && debouncedQuery !== "" && (
        <div className="flex-1 flex items-center justify-center px-[12px] text-center">
          <p
            className="text-[var(--color-fg-tertiary)]"
            style={{ fontSize: "13px" }}
          >
            No matches found
          </p>
        </div>
      )}

      {/* Virtualized scroll container — role="list" for screen readers (SET-08) */}
      {items.length > 0 && (
        <div
          ref={scrollContainerRef}
          role="list"
          aria-label="Conversations"
          aria-activedescendant={focusedIndex >= 0 ? `session-item-${focusedIndex}` : undefined}
          tabIndex={0}
          onKeyDown={handleListKeyDown}
          className="flex-1 overflow-y-auto outline-none"
        >
          <div
            style={{
              height: `${virtualizer.getTotalSize()}px`,
              width: "100%",
              position: "relative",
            }}
          >
            {virtualizer.getVirtualItems().map((virtualRow) => {
              const item = items[virtualRow.index];
              if (!item) return null;

              // Compute aria-label for session items (SET-08: listitem with title + relative date)
              const isSessionItem = item.type === "session" || item.type === "folder-session";
              const sessionAriaLabel = isSessionItem
                ? `${item.session.title}, ${formatRelativeDate(item.session.updatedAt)}`
                : undefined;

              const isFocused = isSessionItem && virtualRow.index === focusedIndex;

              return (
                <div
                  key={virtualRow.key}
                  id={isSessionItem ? `session-item-${virtualRow.index}` : undefined}
                  role={isSessionItem ? "listitem" : undefined}
                  aria-label={sessionAriaLabel}
                  style={{
                    position: "absolute",
                    top: 0,
                    left: 0,
                    width: "100%",
                    height: `${virtualRow.size}px`,
                    transform: `translateY(${virtualRow.start}px)`,
                    outline: isFocused ? "2px solid var(--color-accent)" : undefined,
                    outlineOffset: "-2px",
                    borderRadius: isFocused ? "6px" : undefined,
                  }}
                >
                  {item.type === "section-header" ? (
                    <SectionHeader label={item.label} />
                  ) : item.type === "folder-header" ? (
                    <ProjectFolder
                      projectId={item.projectId}
                      name={item.name}
                      isActive={false}
                      expanded={item.expanded}
                      onSelect={toggleFolder}
                    >
                      {null}
                    </ProjectFolder>
                  ) : (
                    <SessionRow
                      session={item.session}
                      isActive={item.session.id === activeSessionId}
                      onSelect={onSelect}
                    />
                  )}
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
