/**
 * Zustand store for session management.
 *
 * Manages the sidebar session list with CRUD operations, time-bucketed
 * grouping, fork/rename/pin support, and active session tracking.
 * All mutations produce new object references (no in-place mutation)
 * so React re-renders correctly on state changes.
 *
 * Cross-store access: future IPC hooks (Plan 06) hydrate this store
 * via loadSessions() after session_list IPC call.
 */
import { create } from "zustand";
import type { SessionMetadata, SessionGroup } from "../types/session";
import { groupSessionsByTime } from "../types/session";
import type { PermissionMode } from "../types/agent";
import { PERMISSION_MODE_CYCLE } from "../types/agent";

interface SessionState {
  /** Ordered list of session metadata for the sidebar. */
  sessions: SessionMetadata[];

  /** Currently active session ID (null = no session selected). */
  activeSessionId: string | null;

  /**
   * Append a session and set it as the active session.
   *
   * @param meta - Full session metadata to add.
   */
  addSession(meta: SessionMetadata): void;

  /**
   * Remove a session by ID. No-op if ID does not exist.
   * Clears activeSessionId if the deleted session was active.
   *
   * T-04-01: validates id exists before mutation.
   *
   * @param id - Session ID to remove.
   */
  removeSession(id: string): void;

  /**
   * Set the active session by ID.
   *
   * @param id - Session ID to activate.
   */
  setActiveSession(id: string): void;

  /**
   * Rename a session. Updates title and updatedAt. No-op if ID does not exist.
   *
   * T-04-02: validates id exists before mutation.
   *
   * @param id - Session ID to rename.
   * @param title - New title string.
   */
  renameSession(id: string, title: string): void;

  /**
   * Toggle the pinned state of a session.
   *
   * @param id - Session ID to pin/unpin.
   */
  pinSession(id: string): void;

  /**
   * Update session title (auto-titling path, CHAT-14).
   * Also updates updatedAt timestamp.
   *
   * @param id - Session ID to update.
   * @param title - New auto-generated title.
   */
  setTitle(id: string, title: string): void;

  /**
   * Fork a session: create a new session with parentSessionId set.
   *
   * **Optimistic UI:** This creates a local store entry immediately for
   * instant sidebar feedback. Plan 06 wires the IPC fork handler
   * (`commands.forkSession`) as the source of truth, which calls
   * `addSession()` with the canonical server-generated ID. The store-level
   * forkSession provides responsive UX; the IPC result is authoritative.
   *
   * @param parentId - ID of the session to fork from.
   * @returns The new session's UUID.
   */
  forkSession(parentId: string): string;

  /**
   * Replace the entire sessions array (for IPC hydration).
   *
   * T-04-03: caller (IPC hook) should validate payload size.
   *
   * @param sessions - New sessions array from backend.
   */
  loadSessions(sessions: SessionMetadata[]): void;

  /**
   * Get sessions grouped by time buckets for sidebar display.
   *
   * @returns Ordered array of session groups.
   */
  getGroupedSessions(): SessionGroup[];

  /**
   * Search sessions by title (case-insensitive substring match).
   *
   * @param query - Search string.
   * @returns Matching sessions.
   */
  searchSessions(query: string): SessionMetadata[];

  /**
   * Reset store to empty state.
   */
  clearSessions(): void;

  /**
   * Permission mode controlling agent autonomy level for the active session.
   * Cycled by Shift+Tab: normal -> plan -> accept-edits -> normal.
   */
  permissionMode: PermissionMode;

  /**
   * Cycle permission mode: normal -> plan -> accept-edits -> normal.
   */
  cyclePermissionMode(): void;

  /**
   * Set permission mode to a specific value.
   * @param mode - The permission mode to set.
   */
  setPermissionMode(mode: PermissionMode): void;

  /** Set of session IDs currently in incognito mode. */
  incognitoSessions: Set<string>;

  /**
   * Toggle incognito mode for a session.
   * @returns New incognito state (true = incognito ON).
   */
  toggleIncognito(sessionId: string): boolean;

  /**
   * Check if a session is in incognito mode.
   */
  isIncognito(sessionId: string): boolean;

  /** Side chat session ID (forked from active session). Null when closed. */
  sideChatSessionId: string | null;

  /** Open a side chat by forking the active session. No-op if no active session. */
  openSideChat(): void;

  /** Close the side chat panel. */
  closeSideChat(): void;

  /** Toggle side chat open/closed. */
  toggleSideChat(): void;
}

export const useSessionStore = create<SessionState>()((set, get) => ({
  sessions: [],
  activeSessionId: null,
  sideChatSessionId: null,
  permissionMode: "normal" as PermissionMode,
  incognitoSessions: new Set<string>(),

  cyclePermissionMode() {
    set((state) => {
      const idx = PERMISSION_MODE_CYCLE.indexOf(state.permissionMode);
      const next = PERMISSION_MODE_CYCLE[(idx + 1) % PERMISSION_MODE_CYCLE.length]!;
      return { permissionMode: next };
    });
  },

  setPermissionMode(mode) {
    set({ permissionMode: mode });
  },

  addSession(meta) {
    set((state) => ({
      sessions: [...state.sessions, meta],
      activeSessionId: meta.id,
    }));
  },

  removeSession(id) {
    set((state) => {
      // T-04-01: no-op if id not found
      const exists = state.sessions.some((s) => s.id === id);
      if (!exists) return state;

      const sessions = state.sessions.filter((s) => s.id !== id);
      const activeSessionId =
        state.activeSessionId === id ? null : state.activeSessionId;
      const nextIncognito = new Set(state.incognitoSessions);
      nextIncognito.delete(id);
      return { sessions, activeSessionId, incognitoSessions: nextIncognito };
    });
  },

  setActiveSession(id) {
    set({ activeSessionId: id });
  },

  renameSession(id, title) {
    set((state) => {
      const idx = state.sessions.findIndex((s) => s.id === id);
      // T-04-02: no-op if id not found
      if (idx === -1) return state;

      const existing = state.sessions[idx];
      if (existing === undefined) return state;

      const updated: SessionMetadata = {
        ...existing,
        title,
        updatedAt: Date.now(),
      };
      const sessions = [
        ...state.sessions.slice(0, idx),
        updated,
        ...state.sessions.slice(idx + 1),
      ];
      return { sessions };
    });
  },

  pinSession(id) {
    set((state) => {
      const idx = state.sessions.findIndex((s) => s.id === id);
      if (idx === -1) return state;

      const existing = state.sessions[idx];
      if (existing === undefined) return state;

      const updated: SessionMetadata = {
        ...existing,
        pinned: !existing.pinned,
      };
      const sessions = [
        ...state.sessions.slice(0, idx),
        updated,
        ...state.sessions.slice(idx + 1),
      ];
      return { sessions };
    });
  },

  setTitle(id, title) {
    set((state) => {
      const idx = state.sessions.findIndex((s) => s.id === id);
      if (idx === -1) return state;

      const existing = state.sessions[idx];
      if (existing === undefined) return state;

      const updated: SessionMetadata = {
        ...existing,
        title,
        updatedAt: Date.now(),
      };
      const sessions = [
        ...state.sessions.slice(0, idx),
        updated,
        ...state.sessions.slice(idx + 1),
      ];
      return { sessions };
    });
  },

  forkSession(parentId) {
    const state = get();
    const parent = state.sessions.find((s) => s.id === parentId);
    const newId = crypto.randomUUID();
    const now = Date.now();

    const forked: SessionMetadata = {
      id: newId,
      title: parent !== undefined ? `${parent.title} (fork)` : "Untitled (fork)",
      pinned: false,
      createdAt: now,
      updatedAt: now,
      projectId: parent?.projectId ?? null,
      parentSessionId: parentId,
    };

    set((prev) => ({
      sessions: [...prev.sessions, forked],
      activeSessionId: newId,
    }));

    return newId;
  },

  loadSessions(sessions) {
    set({ sessions });
  },

  getGroupedSessions() {
    return groupSessionsByTime(get().sessions);
  },

  searchSessions(query) {
    const lower = query.toLowerCase();
    return get().sessions.filter((s) =>
      s.title.toLowerCase().includes(lower),
    );
  },

  clearSessions() {
    set({ sessions: [], activeSessionId: null, permissionMode: "normal" as PermissionMode, incognitoSessions: new Set() });
  },

  toggleIncognito(sessionId) {
    const current = get().incognitoSessions;
    const next = new Set(current);
    if (next.has(sessionId)) {
      next.delete(sessionId);
    } else {
      next.add(sessionId);
    }
    set({ incognitoSessions: next });
    return next.has(sessionId);
  },

  isIncognito(sessionId) {
    return get().incognitoSessions.has(sessionId);
  },

  openSideChat() {
    const activeId = get().activeSessionId;
    if (!activeId) return;
    const forkedId = get().forkSession(activeId);
    set({ sideChatSessionId: forkedId });
  },

  closeSideChat() {
    set({ sideChatSessionId: null });
  },

  toggleSideChat() {
    if (get().sideChatSessionId) {
      get().closeSideChat();
    } else {
      get().openSideChat();
    }
  },
}));
