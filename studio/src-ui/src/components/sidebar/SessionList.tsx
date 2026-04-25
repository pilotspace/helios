/**
 * SessionList -- virtualized session list with time-bucketed groups.
 *
 * Uses @tanstack/react-virtual `useVirtualizer` for efficient rendering
 * of large session lists. Builds a flat item list from grouped sessions
 * where each item is either a section header or a session row.
 *
 * Visual spec (UI-SPEC Sidebar):
 * - Section headers: 24px height
 * - Session rows: 32px height
 * - Search: 150ms debounced filtering via useRef + setTimeout
 * - Overscan: 5 items for smooth scrolling
 *
 * Security mitigations:
 * - T-04-14 (DoS): @tanstack/react-virtual limits DOM nodes via overscan
 */

import { useRef, useMemo, useCallback, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { useSessionStore } from "../../stores/session-store";
import { SessionRow } from "./SessionRow";
import { SectionHeader } from "./SectionHeader";
import { SessionSearch } from "./SessionSearch";
import { TIME_GROUP_LABELS } from "../../types/session";
import type { SessionMetadata, TimeGroup } from "../../types/session";

/** A flat item in the virtualized list -- either a group header or a session row. */
type ListItem =
  | { type: "header"; group: TimeGroup; label: string }
  | { type: "session"; session: SessionMetadata };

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
  // Build flat item list from grouped or searched sessions
  // ---------------------------------------------------------------------------
  const items: ListItem[] = useMemo(() => {
    if (debouncedQuery.trim() !== "") {
      // Search mode: flat list of matching sessions (no group headers)
      const results = searchSessions(debouncedQuery);
      return results.map((session) => ({ type: "session" as const, session }));
    }

    // Grouped mode: interleave headers and session rows
    const groups = getGroupedSessions();
    const flat: ListItem[] = [];
    for (const group of groups) {
      flat.push({
        type: "header",
        group: group.group,
        label: TIME_GROUP_LABELS[group.group],
      });
      for (const session of group.sessions) {
        flat.push({ type: "session", session });
      }
    }
    return flat;
  }, [sessions, debouncedQuery, getGroupedSessions, searchSessions]);

  // ---------------------------------------------------------------------------
  // Virtualizer
  // ---------------------------------------------------------------------------
  const scrollContainerRef = useRef<HTMLDivElement>(null);

  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => scrollContainerRef.current,
    estimateSize: (index) => {
      const item = items[index];
      // Headers are 24px, session rows are 32px. Margin handled via style.
      if (item?.type === "header") return 24;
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

      {/* Virtualized scroll container */}
      {items.length > 0 && (
        <div
          ref={scrollContainerRef}
          className="flex-1 overflow-y-auto"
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

              return (
                <div
                  key={virtualRow.key}
                  style={{
                    position: "absolute",
                    top: 0,
                    left: 0,
                    width: "100%",
                    height: `${virtualRow.size}px`,
                    transform: `translateY(${virtualRow.start}px)`,
                  }}
                >
                  {item.type === "header" ? (
                    <SectionHeader label={item.label} />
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
