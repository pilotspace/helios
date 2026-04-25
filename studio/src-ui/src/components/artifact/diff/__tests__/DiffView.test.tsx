/**
 * Tests for diff view component pure helpers.
 *
 * Following project convention (no @testing-library/react), tests cover
 * extracted pure helper functions:
 * - formatHunkHeader: produces standard diff header string
 * - splitHunkLines: splits content into renderable lines
 * - partitionHunks: splits hunks into old/new side columns
 * - pickDiffDisplayState: determines which UI state to show
 */
import { describe, it, expect } from "vitest";
import { formatHunkHeader, splitHunkLines } from "../DiffHunk";
import { partitionHunks } from "../SideBySideDiff";
import { pickDiffDisplayState } from "../DiffView";
import type { DiffHunkInfo } from "../../../../stores/artifact-store";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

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
    content: "line\n",
    ...overrides,
  };
}

// ===========================================================================
// formatHunkHeader
// ===========================================================================

describe("formatHunkHeader", () => {
  it("formats standard hunk header", () => {
    const h = hunk("delete", {
      old_start: 10,
      old_count: 3,
      new_start: 10,
      new_count: 5,
    });
    expect(formatHunkHeader(h)).toBe("@@ -10,3 +10,5 @@");
  });

  it("formats insert-only hunk header", () => {
    const h = hunk("insert", {
      old_start: 5,
      old_count: 0,
      new_start: 5,
      new_count: 2,
    });
    expect(formatHunkHeader(h)).toBe("@@ -5,0 +5,2 @@");
  });

  it("formats equal hunk header", () => {
    const h = hunk("equal", {
      old_start: 1,
      old_count: 10,
      new_start: 1,
      new_count: 10,
    });
    expect(formatHunkHeader(h)).toBe("@@ -1,10 +1,10 @@");
  });
});

// ===========================================================================
// splitHunkLines
// ===========================================================================

describe("splitHunkLines", () => {
  it("splits content by newlines, dropping trailing empty", () => {
    expect(splitHunkLines("a\nb\nc\n")).toEqual(["a", "b", "c"]);
  });

  it("handles content without trailing newline", () => {
    expect(splitHunkLines("a\nb")).toEqual(["a", "b"]);
  });

  it("returns empty array for empty string", () => {
    expect(splitHunkLines("")).toEqual([]);
  });

  it("handles single line with newline", () => {
    expect(splitHunkLines("single\n")).toEqual(["single"]);
  });
});

// ===========================================================================
// partitionHunks
// ===========================================================================

describe("partitionHunks", () => {
  it("equal hunks appear on both sides", () => {
    const hunks = [hunk("equal")];
    const { oldHunks, newHunks } = partitionHunks(hunks);
    expect(oldHunks).toHaveLength(1);
    expect(newHunks).toHaveLength(1);
    expect(oldHunks[0]?.hunk.op).toBe("equal");
    expect(newHunks[0]?.hunk.op).toBe("equal");
  });

  it("delete hunk appears on old side, null on new side", () => {
    const hunks = [hunk("delete")];
    const { oldHunks, newHunks } = partitionHunks(hunks);
    expect(oldHunks[0]?.hunk.op).toBe("delete");
    expect(newHunks[0]).toBeNull();
  });

  it("insert hunk appears on new side, null on old side", () => {
    const hunks = [hunk("insert")];
    const { oldHunks, newHunks } = partitionHunks(hunks);
    expect(oldHunks[0]).toBeNull();
    expect(newHunks[0]?.hunk.op).toBe("insert");
  });

  it("mixed hunks maintain alignment", () => {
    const hunks = [
      hunk("equal"),
      hunk("delete"),
      hunk("insert"),
      hunk("equal"),
    ];
    const { oldHunks, newHunks } = partitionHunks(hunks);

    expect(oldHunks).toHaveLength(4);
    expect(newHunks).toHaveLength(4);

    // equal on both sides
    expect(oldHunks[0]?.hunk.op).toBe("equal");
    expect(newHunks[0]?.hunk.op).toBe("equal");

    // delete on old, null on new
    expect(oldHunks[1]?.hunk.op).toBe("delete");
    expect(newHunks[1]).toBeNull();

    // null on old, insert on new
    expect(oldHunks[2]).toBeNull();
    expect(newHunks[2]?.hunk.op).toBe("insert");

    // equal on both sides
    expect(oldHunks[3]?.hunk.op).toBe("equal");
    expect(newHunks[3]?.hunk.op).toBe("equal");
  });

  it("preserves original index for accept/reject mapping", () => {
    const hunks = [hunk("equal"), hunk("delete"), hunk("insert")];
    const { oldHunks, newHunks } = partitionHunks(hunks);

    expect(oldHunks[0]?.originalIndex).toBe(0);
    expect(oldHunks[1]?.originalIndex).toBe(1);
    expect(newHunks[2]?.originalIndex).toBe(2);
  });
});

// ===========================================================================
// pickDiffDisplayState
// ===========================================================================

describe("pickDiffDisplayState", () => {
  it('returns "inactive" when not active', () => {
    expect(
      pickDiffDisplayState({
        isLoading: false,
        error: null,
        hunkCount: 0,
        isActive: false,
      }),
    ).toBe("inactive");
  });

  it('returns "loading" when loading', () => {
    expect(
      pickDiffDisplayState({
        isLoading: true,
        error: null,
        hunkCount: 0,
        isActive: true,
      }),
    ).toBe("loading");
  });

  it('returns "error" when error is set', () => {
    expect(
      pickDiffDisplayState({
        isLoading: false,
        error: "Timeout",
        hunkCount: 0,
        isActive: true,
      }),
    ).toBe("error");
  });

  it('returns "empty" when no hunks and no error', () => {
    expect(
      pickDiffDisplayState({
        isLoading: false,
        error: null,
        hunkCount: 0,
        isActive: true,
      }),
    ).toBe("empty");
  });

  it('returns "diff" when hunks are present', () => {
    expect(
      pickDiffDisplayState({
        isLoading: false,
        error: null,
        hunkCount: 5,
        isActive: true,
      }),
    ).toBe("diff");
  });
});
