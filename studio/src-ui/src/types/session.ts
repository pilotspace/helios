/**
 * Session type contracts for Phase 4 session management.
 *
 * All downstream components (sidebar, session list, fork UI) build against
 * these stable types. No runtime dependencies -- pure types, constants,
 * and one pure grouping function.
 */

// ---------------------------------------------------------------------------
// Session metadata
// ---------------------------------------------------------------------------

/** Session metadata stored in the session sidebar list. */
export interface SessionMetadata {
  /** Unique session identifier (UUID). */
  id: string;
  /** Display title (AI-generated after 50 tokens, CHAT-14). */
  title: string;
  /** Whether the session is pinned to the top of the sidebar (SESS-01). */
  pinned: boolean;
  /** Unix timestamp (ms) when session was created. */
  createdAt: number;
  /** Unix timestamp (ms) when session was last updated. */
  updatedAt: number;
  /** Project this session belongs to (null = unassigned). */
  projectId: string | null;
  /** Parent session ID if this session was forked (SESS-03). */
  parentSessionId: string | null;
}

// ---------------------------------------------------------------------------
// Time grouping
// ---------------------------------------------------------------------------

/** Time-based grouping buckets for the sidebar (SESS-01). */
export type TimeGroup =
  | "pinned"
  | "today"
  | "yesterday"
  | "last7days"
  | "last30days"
  | "older";

/** A group of sessions under a time label. */
export interface SessionGroup {
  /** The time bucket this group represents. */
  group: TimeGroup;
  /** Sessions in this bucket, sorted by updatedAt descending. */
  sessions: SessionMetadata[];
}

/** Display labels for each time group. */
export const TIME_GROUP_LABELS: Record<TimeGroup, string> = {
  pinned: "Pinned",
  today: "Today",
  yesterday: "Yesterday",
  last7days: "Last 7 days",
  last30days: "Last 30 days",
  older: "Older",
};

/** Display order for time groups. */
const GROUP_ORDER: readonly TimeGroup[] = [
  "pinned",
  "today",
  "yesterday",
  "last7days",
  "last30days",
  "older",
] as const;

/**
 * Group sessions into time-based buckets for sidebar display.
 *
 * Uses midnight (UTC) boundaries for day buckets, not 24h offsets.
 * Pinned sessions always appear in the "pinned" group regardless of date.
 * Empty groups are omitted from the result.
 * Within each group, sessions are sorted by updatedAt descending.
 *
 * @param sessions - Array of session metadata to group.
 * @param now - Reference timestamp in ms (defaults to Date.now()).
 * @returns Ordered array of session groups.
 */
export function groupSessionsByTime(
  sessions: SessionMetadata[],
  now: number = Date.now(),
): SessionGroup[] {
  if (sessions.length === 0) return [];

  // Compute midnight boundaries relative to `now` (UTC)
  const nowDate = new Date(now);
  const todayStart = Date.UTC(
    nowDate.getUTCFullYear(),
    nowDate.getUTCMonth(),
    nowDate.getUTCDate(),
  );
  const yesterdayStart = todayStart - 86400_000;
  const sevenDaysStart = todayStart - 7 * 86400_000;
  const thirtyDaysStart = todayStart - 30 * 86400_000;

  // Bucket map: TimeGroup -> SessionMetadata[]
  const buckets = new Map<TimeGroup, SessionMetadata[]>();

  for (const session of sessions) {
    let bucket: TimeGroup;

    if (session.pinned) {
      bucket = "pinned";
    } else if (session.updatedAt >= todayStart) {
      bucket = "today";
    } else if (session.updatedAt >= yesterdayStart) {
      bucket = "yesterday";
    } else if (session.updatedAt >= sevenDaysStart) {
      bucket = "last7days";
    } else if (session.updatedAt >= thirtyDaysStart) {
      bucket = "last30days";
    } else {
      bucket = "older";
    }

    const existing = buckets.get(bucket);
    if (existing !== undefined) {
      existing.push(session);
    } else {
      buckets.set(bucket, [session]);
    }
  }

  // Build result in display order, omitting empty groups
  const result: SessionGroup[] = [];
  for (const group of GROUP_ORDER) {
    const groupSessions = buckets.get(group);
    if (groupSessions !== undefined && groupSessions.length > 0) {
      // Sort by updatedAt descending within each group
      groupSessions.sort((a, b) => b.updatedAt - a.updatedAt);
      result.push({ group, sessions: groupSessions });
    }
  }

  return result;
}
