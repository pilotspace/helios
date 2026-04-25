/**
 * TDD tests for useDiffView hook (Plan 08-05 Task 1).
 *
 * Tests the pure function `buildMergedContent` and helper `countChangedLines`
 * for diff merge logic: accept/reject/pending decisions, layout mode selection,
 * and edge cases (all accepted = newContent, all rejected = oldContent).
 *
 * RED phase: all tests fail until use-diff-view.ts is implemented.
 * GREEN phase: all tests pass.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import type { DiffHunkInfo, HunkDecision } from "../../stores/artifact-store";

// ---------------------------------------------------------------------------
// Mock @tauri-apps/api/core -- jsdom has no Tauri runtime
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Mock IPC bindings -- intercept diff/update/version calls
// ---------------------------------------------------------------------------
const mockArtifactDiff = vi.fn();
const mockArtifactUpdate = vi.fn();
const mockArtifactGetVersion = vi.fn();
vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactDiff: (...args: unknown[]) => mockArtifactDiff(...args),
    artifactUpdate: (...args: unknown[]) => mockArtifactUpdate(...args),
    artifactGetVersion: (...args: unknown[]) => mockArtifactGetVersion(...args),
  },
}));

import {
  buildMergedContent,
  countChangedLines,
  pickLayoutMode,
} from "../use-diff-view";
import { useArtifactStore } from "../../stores/artifact-store";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/** Create a DiffHunkInfo for tests. */
function hunk(
  op: "insert" | "delete" | "equal",
  overrides: Partial<DiffHunkInfo> = {},
): DiffHunkInfo {
  return {
    op,
    old_start: 0,
    old_count: op === "insert" ? 0 : 1,
    new_start: 0,
    new_count: op === "delete" ? 0 : 1,
    content: op === "equal" ? "context line\n" : op === "insert" ? "new line\n" : "old line\n",
    ...overrides,
  };
}

// ===========================================================================
// buildMergedContent
// ===========================================================================

describe("buildMergedContent", () => {
  it("simple insert: accept includes new lines", () => {
    const oldContent = "line1\nline2\n";
    const newContent = "line1\ninserted\nline2\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "line1\n" }),
      hunk("insert", { old_start: 1, old_count: 0, new_start: 1, new_count: 1, content: "inserted\n" }),
      hunk("equal", { old_start: 1, old_count: 1, new_start: 2, new_count: 1, content: "line2\n" }),
    ];
    const decisions: Record<number, HunkDecision> = { 0: "accepted", 1: "accepted", 2: "accepted" };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("line1\ninserted\nline2\n");
  });

  it("simple insert: reject excludes new lines", () => {
    const oldContent = "line1\nline2\n";
    const newContent = "line1\ninserted\nline2\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "line1\n" }),
      hunk("insert", { old_start: 1, old_count: 0, new_start: 1, new_count: 1, content: "inserted\n" }),
      hunk("equal", { old_start: 1, old_count: 1, new_start: 2, new_count: 1, content: "line2\n" }),
    ];
    const decisions: Record<number, HunkDecision> = { 0: "accepted", 1: "rejected", 2: "accepted" };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("line1\nline2\n");
  });

  it("simple delete: accept removes old lines", () => {
    const oldContent = "line1\ndeleted\nline2\n";
    const newContent = "line1\nline2\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "line1\n" }),
      hunk("delete", { old_start: 1, old_count: 1, new_start: 1, new_count: 0, content: "deleted\n" }),
      hunk("equal", { old_start: 2, old_count: 1, new_start: 1, new_count: 1, content: "line2\n" }),
    ];
    const decisions: Record<number, HunkDecision> = { 0: "accepted", 1: "accepted", 2: "accepted" };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("line1\nline2\n");
  });

  it("simple delete: reject keeps old lines", () => {
    const oldContent = "line1\ndeleted\nline2\n";
    const newContent = "line1\nline2\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "line1\n" }),
      hunk("delete", { old_start: 1, old_count: 1, new_start: 1, new_count: 0, content: "deleted\n" }),
      hunk("equal", { old_start: 2, old_count: 1, new_start: 1, new_count: 1, content: "line2\n" }),
    ];
    const decisions: Record<number, HunkDecision> = { 0: "accepted", 1: "rejected", 2: "accepted" };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("line1\ndeleted\nline2\n");
  });

  it("replace (delete+insert pair): accept uses new content", () => {
    const oldContent = "line1\nold_replaced\nline3\n";
    const newContent = "line1\nnew_replaced\nline3\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "line1\n" }),
      hunk("delete", { old_start: 1, old_count: 1, new_start: 1, new_count: 0, content: "old_replaced\n" }),
      hunk("insert", { old_start: 2, old_count: 0, new_start: 1, new_count: 1, content: "new_replaced\n" }),
      hunk("equal", { old_start: 2, old_count: 1, new_start: 2, new_count: 1, content: "line3\n" }),
    ];
    const decisions: Record<number, HunkDecision> = {
      0: "accepted",
      1: "accepted",
      2: "accepted",
      3: "accepted",
    };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("line1\nnew_replaced\nline3\n");
  });

  it("replace (delete+insert pair): reject keeps old content", () => {
    const oldContent = "line1\nold_replaced\nline3\n";
    const newContent = "line1\nnew_replaced\nline3\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "line1\n" }),
      hunk("delete", { old_start: 1, old_count: 1, new_start: 1, new_count: 0, content: "old_replaced\n" }),
      hunk("insert", { old_start: 2, old_count: 0, new_start: 1, new_count: 1, content: "new_replaced\n" }),
      hunk("equal", { old_start: 2, old_count: 1, new_start: 2, new_count: 1, content: "line3\n" }),
    ];
    const decisions: Record<number, HunkDecision> = {
      0: "accepted",
      1: "rejected",
      2: "rejected",
      3: "accepted",
    };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("line1\nold_replaced\nline3\n");
  });

  it("mixed: some accepted, some rejected, some pending (pending keeps old)", () => {
    const oldContent = "a\nb\nc\nd\n";
    const newContent = "a\nB\nc\nD\n";
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_start: 0, old_count: 1, new_start: 0, new_count: 1, content: "a\n" }),
      hunk("delete", { old_start: 1, old_count: 1, new_start: 1, new_count: 0, content: "b\n" }),
      hunk("insert", { old_start: 2, old_count: 0, new_start: 1, new_count: 1, content: "B\n" }),
      hunk("equal", { old_start: 2, old_count: 1, new_start: 2, new_count: 1, content: "c\n" }),
      hunk("delete", { old_start: 3, old_count: 1, new_start: 3, new_count: 0, content: "d\n" }),
      hunk("insert", { old_start: 4, old_count: 0, new_start: 3, new_count: 1, content: "D\n" }),
    ];
    // First replace: accepted (b->B), second replace: pending (d->D keeps old)
    const decisions: Record<number, HunkDecision> = {
      0: "accepted",
      1: "accepted",  // delete "b" accepted
      2: "accepted",  // insert "B" accepted
      3: "accepted",
      4: "pending",   // delete "d" pending -> keep "d"
      5: "pending",   // insert "D" pending -> exclude "D"
    };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("a\nB\nc\nd\n");
  });

  it("all accepted equals new content", () => {
    const oldContent = "old1\nold2\nold3\n";
    const newContent = "new1\nnew2\nnew3\n";
    const hunks: DiffHunkInfo[] = [
      hunk("delete", { old_start: 0, old_count: 3, new_start: 0, new_count: 0, content: "old1\nold2\nold3\n" }),
      hunk("insert", { old_start: 3, old_count: 0, new_start: 0, new_count: 3, content: "new1\nnew2\nnew3\n" }),
    ];
    const decisions: Record<number, HunkDecision> = { 0: "accepted", 1: "accepted" };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("new1\nnew2\nnew3\n");
  });

  it("all rejected equals old content", () => {
    const oldContent = "old1\nold2\nold3\n";
    const newContent = "new1\nnew2\nnew3\n";
    const hunks: DiffHunkInfo[] = [
      hunk("delete", { old_start: 0, old_count: 3, new_start: 0, new_count: 0, content: "old1\nold2\nold3\n" }),
      hunk("insert", { old_start: 3, old_count: 0, new_start: 0, new_count: 3, content: "new1\nnew2\nnew3\n" }),
    ];
    const decisions: Record<number, HunkDecision> = { 0: "rejected", 1: "rejected" };

    const result = buildMergedContent(oldContent, newContent, hunks, decisions);
    expect(result).toBe("old1\nold2\nold3\n");
  });
});

// ===========================================================================
// countChangedLines
// ===========================================================================

describe("countChangedLines", () => {
  it("correctly sums insert + delete line counts", () => {
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_count: 5, new_count: 5 }),
      hunk("insert", { old_count: 0, new_count: 3 }),
      hunk("delete", { old_count: 2, new_count: 0 }),
      hunk("equal", { old_count: 10, new_count: 10 }),
    ];
    // 3 insert lines + 2 delete lines = 5
    expect(countChangedLines(hunks)).toBe(5);
  });

  it("returns 0 for only equal hunks", () => {
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_count: 10, new_count: 10 }),
    ];
    expect(countChangedLines(hunks)).toBe(0);
  });

  it("returns correct count for all-insert hunks", () => {
    const hunks: DiffHunkInfo[] = [
      hunk("insert", { old_count: 0, new_count: 15 }),
    ];
    expect(countChangedLines(hunks)).toBe(15);
  });
});

// ===========================================================================
// pickLayoutMode
// ===========================================================================

describe("pickLayoutMode", () => {
  it("returns inline for 5 changed lines", () => {
    const hunks: DiffHunkInfo[] = [
      hunk("equal", { old_count: 10, new_count: 10 }),
      hunk("insert", { old_count: 0, new_count: 3 }),
      hunk("delete", { old_count: 2, new_count: 0 }),
    ];
    // 3 + 2 = 5 <= 10 -> inline
    expect(pickLayoutMode(hunks)).toBe("inline");
  });

  it("returns inline for exactly 10 changed lines", () => {
    const hunks: DiffHunkInfo[] = [
      hunk("insert", { old_count: 0, new_count: 5 }),
      hunk("delete", { old_count: 5, new_count: 0 }),
    ];
    // 5 + 5 = 10 <= 10 -> inline
    expect(pickLayoutMode(hunks)).toBe("inline");
  });

  it("returns side-by-side for 15 changed lines", () => {
    const hunks: DiffHunkInfo[] = [
      hunk("insert", { old_count: 0, new_count: 10 }),
      hunk("delete", { old_count: 5, new_count: 0 }),
    ];
    // 10 + 5 = 15 > 10 -> side-by-side
    expect(pickLayoutMode(hunks)).toBe("side-by-side");
  });

  it("returns inline for empty hunks", () => {
    expect(pickLayoutMode([])).toBe("inline");
  });
});

// ===========================================================================
// fetchDiff timeout (5s)
// ===========================================================================

describe("fetchDiff timeout", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    useArtifactStore.getState().reset();

    // Open a tab and enter diff mode
    useArtifactStore.getState().openTab({
      artifactId: "art_001",
      kind: "code",
      title: "Test",
      versionId: "ver_002",
    });
    useArtifactStore.getState().setContent("art_001", "content", 7);
    useArtifactStore.getState().enterDiffMode("art_001", "ver_001", "ver_002");
  });

  afterEach(() => {
    vi.useRealTimers();
    mockArtifactDiff.mockReset();
    mockArtifactGetVersion.mockReset();
  });

  it("fetchDiff rejects after 5s with timeout error message", async () => {
    // Arrange: artifactDiff never resolves
    mockArtifactDiff.mockReturnValue(new Promise(() => {}));
    // Mock version fetch for content retrieval
    mockArtifactGetVersion.mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_001",
        kind: "code",
        title: "Test",
        content: "old",
        version_id: "ver_001",
        version_number: 1,
        created_by: "agent",
      },
    });

    // Import the fetchDiff helper
    const { createDiffController } = await import("../use-diff-view");
    const controller = createDiffController("art_001");

    // Act: start the fetch
    const fetchPromise = controller.fetchDiff();

    // Fast-forward 5s
    vi.advanceTimersByTime(5000);

    // Assert: should reject/resolve with error
    const result = await fetchPromise;
    expect(result.error).toContain("taking longer than expected");

    controller.cleanup();
  });
});
