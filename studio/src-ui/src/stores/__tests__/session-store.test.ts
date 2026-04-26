/**
 * RED gate tests for useSessionStore and groupSessionsByTime.
 *
 * All assertions here MUST fail before store implementation exists.
 * Tests exercise behavioral invariants that tsc --noEmit alone cannot verify.
 *
 * Uses a fixed NOW constant so time-bucket tests are deterministic
 * regardless of when the suite runs.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";
import { useSessionStore } from "../session-store";
import {
  groupSessionsByTime,
  type SessionMetadata,
  type TimeGroup,
} from "../../types/session";

// Fixed reference timestamp: 2026-04-25T12:00:00Z (noon UTC, a Friday)
const NOW = new Date("2026-04-25T12:00:00Z").getTime();

// Midnight boundaries relative to NOW (UTC)
const TODAY_START = new Date("2026-04-25T00:00:00Z").getTime();
const YESTERDAY_START = new Date("2026-04-24T00:00:00Z").getTime();

/** Helper to create a SessionMetadata with sensible defaults. */
function makeSession(overrides: Partial<SessionMetadata> = {}): SessionMetadata {
  return {
    id: crypto.randomUUID(),
    title: "Test Session",
    pinned: false,
    createdAt: NOW,
    updatedAt: NOW,
    projectId: null,
    parentSessionId: null,
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// groupSessionsByTime (pure function)
// ---------------------------------------------------------------------------

describe("groupSessionsByTime", () => {
  it("returns empty array for empty input", () => {
    const result = groupSessionsByTime([], NOW);
    expect(result).toEqual([]);
  });

  it("places a session created today in the 'today' group", () => {
    const session = makeSession({ updatedAt: TODAY_START + 3600_000 }); // 1am today
    const groups = groupSessionsByTime([session], NOW);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.group).toBe("today");
    expect(groups[0]?.sessions).toHaveLength(1);
  });

  it("places pinned sessions in 'pinned' group regardless of date", () => {
    const oldPinned = makeSession({
      pinned: true,
      updatedAt: NOW - 60 * 86400_000, // 60 days ago
    });
    const groups = groupSessionsByTime([oldPinned], NOW);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.group).toBe("pinned");
  });

  it("places sessions from yesterday in 'yesterday' group", () => {
    const session = makeSession({
      updatedAt: YESTERDAY_START + 3600_000, // 1am yesterday
    });
    const groups = groupSessionsByTime([session], NOW);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.group).toBe("yesterday");
  });

  it("places sessions from 3 days ago in 'last7days' group", () => {
    const threeDaysAgo = new Date("2026-04-22T10:00:00Z").getTime();
    const session = makeSession({ updatedAt: threeDaysAgo });
    const groups = groupSessionsByTime([session], NOW);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.group).toBe("last7days");
  });

  it("returns groups in display order with empty groups omitted", () => {
    const pinned = makeSession({ pinned: true, updatedAt: NOW - 60 * 86400_000 });
    const today = makeSession({ updatedAt: TODAY_START + 1000 });
    const yesterday = makeSession({ updatedAt: YESTERDAY_START + 1000 });
    const week = makeSession({
      updatedAt: new Date("2026-04-20T10:00:00Z").getTime(), // 5 days ago
    });
    const month = makeSession({
      updatedAt: new Date("2026-04-05T10:00:00Z").getTime(), // 20 days ago
    });
    const older = makeSession({
      updatedAt: new Date("2025-01-01T10:00:00Z").getTime(), // very old
    });

    const groups = groupSessionsByTime(
      [older, month, week, yesterday, today, pinned],
      NOW,
    );

    // Should contain all 6 groups in display order
    expect(groups).toHaveLength(6);
    const order: TimeGroup[] = groups.map((g) => g.group);
    expect(order).toEqual([
      "pinned",
      "today",
      "yesterday",
      "last7days",
      "last30days",
      "older",
    ]);
  });

  it("sorts sessions within each group by updatedAt descending", () => {
    const early = makeSession({
      id: "early",
      updatedAt: TODAY_START + 1000,
    });
    const late = makeSession({
      id: "late",
      updatedAt: TODAY_START + 5000,
    });
    const groups = groupSessionsByTime([early, late], NOW);
    expect(groups).toHaveLength(1);
    expect(groups[0]?.sessions[0]?.id).toBe("late");
    expect(groups[0]?.sessions[1]?.id).toBe("early");
  });
});

// ---------------------------------------------------------------------------
// useSessionStore (Zustand store)
// ---------------------------------------------------------------------------

describe("useSessionStore", () => {
  beforeEach(() => {
    useSessionStore.getState().clearSessions();
  });

  it("initial state has empty sessions array and null activeSessionId", () => {
    const state = useSessionStore.getState();
    expect(state.sessions).toEqual([]);
    expect(state.activeSessionId).toBeNull();
  });

  it("addSession appends to sessions and sets activeSessionId", () => {
    const session = makeSession({ id: "s1", title: "First" });
    useSessionStore.getState().addSession(session);
    const state = useSessionStore.getState();
    expect(state.sessions).toHaveLength(1);
    expect(state.sessions[0]?.id).toBe("s1");
    expect(state.activeSessionId).toBe("s1");
  });

  it("removeSession removes matching session", () => {
    const s1 = makeSession({ id: "s1" });
    const s2 = makeSession({ id: "s2" });
    const store = useSessionStore.getState();
    store.addSession(s1);
    store.addSession(s2);
    useSessionStore.getState().removeSession("s1");
    const state = useSessionStore.getState();
    expect(state.sessions).toHaveLength(1);
    expect(state.sessions[0]?.id).toBe("s2");
  });

  it("removeSession clears activeSessionId when deleted session is active", () => {
    const session = makeSession({ id: "active-one" });
    useSessionStore.getState().addSession(session);
    expect(useSessionStore.getState().activeSessionId).toBe("active-one");
    useSessionStore.getState().removeSession("active-one");
    expect(useSessionStore.getState().activeSessionId).toBeNull();
  });

  it("removeSession of non-existent id is no-op", () => {
    const session = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().removeSession("NONEXISTENT");
    expect(useSessionStore.getState().sessions).toHaveLength(1);
  });

  it("setActiveSession updates activeSessionId", () => {
    const session = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().setActiveSession("s1");
    expect(useSessionStore.getState().activeSessionId).toBe("s1");
  });

  it("renameSession updates title and updatedAt", () => {
    const session = makeSession({ id: "s1", title: "Old", updatedAt: 1000 });
    useSessionStore.getState().addSession(session);
    const before = useSessionStore.getState().sessions[0]?.updatedAt;
    useSessionStore.getState().renameSession("s1", "New Title");
    const state = useSessionStore.getState();
    const updated = state.sessions[0];
    expect(updated?.title).toBe("New Title");
    expect(updated?.updatedAt).toBeGreaterThan(before ?? 0);
  });

  it("renameSession with non-existent id is no-op", () => {
    const session = makeSession({ id: "s1", title: "Original" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().renameSession("NONEXISTENT", "Changed");
    expect(useSessionStore.getState().sessions[0]?.title).toBe("Original");
  });

  it("pinSession toggles pinned from false to true", () => {
    const session = makeSession({ id: "s1", pinned: false });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().pinSession("s1");
    expect(useSessionStore.getState().sessions[0]?.pinned).toBe(true);
  });

  it("pinSession toggles pinned from true to false (unpin)", () => {
    const session = makeSession({ id: "s1", pinned: true });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().pinSession("s1");
    expect(useSessionStore.getState().sessions[0]?.pinned).toBe(false);
  });

  it("setTitle updates session title (auto-titling path)", () => {
    const session = makeSession({ id: "s1", title: "Untitled" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().setTitle("s1", "AI Generated Title");
    const updated = useSessionStore.getState().sessions[0];
    expect(updated?.title).toBe("AI Generated Title");
    // updatedAt should also change
    expect(updated?.updatedAt).toBeGreaterThanOrEqual(NOW);
  });

  it("forkSession creates new session with parentSessionId and '(fork)' suffix", () => {
    const parent = makeSession({ id: "parent-1", title: "Original Chat" });
    useSessionStore.getState().addSession(parent);
    const newId = useSessionStore.getState().forkSession("parent-1");

    // (a) Returns a non-empty string id
    expect(typeof newId).toBe("string");
    expect(newId.length).toBeGreaterThan(0);

    // (b) New session exists in the array
    const state = useSessionStore.getState();
    expect(state.sessions).toHaveLength(2);

    const forked = state.sessions.find((s) => s.id === newId);
    expect(forked).toBeDefined();

    // (c) Title has " (fork)" suffix
    expect(forked?.title).toBe("Original Chat (fork)");

    // (d) parentSessionId points to parent
    expect(forked?.parentSessionId).toBe("parent-1");

    // (e) activeSessionId is updated to the new forked session
    expect(state.activeSessionId).toBe(newId);
  });

  it("loadSessions replaces entire sessions array", () => {
    const s1 = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(s1);
    const newSessions = [
      makeSession({ id: "s2" }),
      makeSession({ id: "s3" }),
    ];
    useSessionStore.getState().loadSessions(newSessions);
    const state = useSessionStore.getState();
    expect(state.sessions).toHaveLength(2);
    expect(state.sessions[0]?.id).toBe("s2");
    expect(state.sessions[1]?.id).toBe("s3");
  });

  it("searchSessions returns matching sessions (case-insensitive)", () => {
    const s1 = makeSession({ id: "s1", title: "React Tutorial" });
    const s2 = makeSession({ id: "s2", title: "Rust Guide" });
    const s3 = makeSession({ id: "s3", title: "react patterns" });
    const store = useSessionStore.getState();
    store.addSession(s1);
    store.addSession(s2);
    store.addSession(s3);
    const results = useSessionStore.getState().searchSessions("react");
    expect(results).toHaveLength(2);
    const ids = results.map((s) => s.id);
    expect(ids).toContain("s1");
    expect(ids).toContain("s3");
  });

  it("clearSessions resets to empty state", () => {
    const s1 = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(s1);
    useSessionStore.getState().clearSessions();
    const state = useSessionStore.getState();
    expect(state.sessions).toEqual([]);
    expect(state.activeSessionId).toBeNull();
  });

  // ---------------------------------------------------------------------------
  // Incognito state (MEM-S02)
  // ---------------------------------------------------------------------------

  it("toggleIncognito sets incognito ON for a session; isIncognito returns true", () => {
    const session = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(session);
    const result = useSessionStore.getState().toggleIncognito("s1");
    expect(result).toBe(true);
    expect(useSessionStore.getState().isIncognito("s1")).toBe(true);
  });

  it("toggleIncognito again sets incognito OFF; isIncognito returns false", () => {
    const session = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().toggleIncognito("s1"); // ON
    const result = useSessionStore.getState().toggleIncognito("s1"); // OFF
    expect(result).toBe(false);
    expect(useSessionStore.getState().isIncognito("s1")).toBe(false);
  });

  it("isIncognito returns false for unknown session id (default)", () => {
    expect(useSessionStore.getState().isIncognito("unknown-id")).toBe(false);
  });

  it("removeSession also clears incognito state for that session", () => {
    const session = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(session);
    useSessionStore.getState().toggleIncognito("s1");
    expect(useSessionStore.getState().isIncognito("s1")).toBe(true);
    useSessionStore.getState().removeSession("s1");
    expect(useSessionStore.getState().isIncognito("s1")).toBe(false);
  });

  it("clearSessions also clears all incognito state", () => {
    const s1 = makeSession({ id: "s1" });
    const s2 = makeSession({ id: "s2" });
    useSessionStore.getState().addSession(s1);
    useSessionStore.getState().addSession(s2);
    useSessionStore.getState().toggleIncognito("s1");
    useSessionStore.getState().toggleIncognito("s2");
    useSessionStore.getState().clearSessions();
    expect(useSessionStore.getState().incognitoSessions.size).toBe(0);
  });

  it("incognito state does not affect other sessions", () => {
    const s1 = makeSession({ id: "s1" });
    const s2 = makeSession({ id: "s2" });
    useSessionStore.getState().addSession(s1);
    useSessionStore.getState().addSession(s2);
    useSessionStore.getState().toggleIncognito("s1");
    expect(useSessionStore.getState().isIncognito("s1")).toBe(true);
    expect(useSessionStore.getState().isIncognito("s2")).toBe(false);
  });

  it("getGroupedSessions returns grouped sessions from store state", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(NOW));
    try {
      const pinned = makeSession({
        id: "p1",
        pinned: true,
        updatedAt: NOW - 10 * 86400_000,
      });
      const today = makeSession({
        id: "t1",
        updatedAt: TODAY_START + 1000,
      });
      const store = useSessionStore.getState();
      store.addSession(pinned);
      store.addSession(today);
      const groups = useSessionStore.getState().getGroupedSessions();
      expect(groups.length).toBeGreaterThanOrEqual(2);
      const groupNames = groups.map((g) => g.group);
      expect(groupNames).toContain("pinned");
      expect(groupNames).toContain("today");
    } finally {
      vi.useRealTimers();
    }
  });

  it("addSession produces new array reference for React re-render", () => {
    const s1 = makeSession({ id: "s1" });
    useSessionStore.getState().addSession(s1);
    const before = useSessionStore.getState().sessions;
    const s2 = makeSession({ id: "s2" });
    useSessionStore.getState().addSession(s2);
    const after = useSessionStore.getState().sessions;
    expect(after).not.toBe(before);
  });
});
