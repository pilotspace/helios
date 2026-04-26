/**
 * RED gate tests for useMemoryStore and showMemoryWriteToast.
 *
 * All assertions here MUST fail before store/toast implementation exists.
 * Tests exercise behavioral invariants specified in 09-02-PLAN.md.
 *
 * Uses direct getState()/setState() calls (no React rendering),
 * matching the session-store.test.ts pattern.
 */
import { describe, it, expect, beforeEach, vi } from "vitest";
import type { CitationHit, MemoryEntry } from "../../types/memory";

// These imports will fail until implementation exists — that is the RED gate.
import { useMemoryStore } from "../memory-store";

// Mock sonner for toast tests
vi.mock("sonner", () => ({
  toast: {
    custom: vi.fn().mockReturnValue("toast-id-1"),
    dismiss: vi.fn(),
  },
}));

/** Helper to create a CitationHit with sensible defaults. */
function makeCitationHit(
  overrides: Partial<CitationHit> = {},
): CitationHit {
  return {
    source_title: "Test Source",
    snippet: "Some relevant snippet from memory",
    hlc_timestamp: 1700000000000,
    relevance_score: 0.85,
    ...overrides,
  };
}

/** Helper to create a MemoryEntry with sensible defaults. */
function makeEntry(overrides: Partial<MemoryEntry> = {}): MemoryEntry {
  return {
    id: crypto.randomUUID(),
    content: "Test memory content",
    summary: "Test summary",
    project_id: "proj-1",
    source: "helios:transcript/proj-1/session-1",
    valid_time: Date.now(),
    transaction_time: Date.now(),
    superseded_at: null,
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// useMemoryStore — Citation management
// ---------------------------------------------------------------------------

describe("useMemoryStore — citations", () => {
  beforeEach(() => {
    useMemoryStore.getState().clearMemory();
  });

  it("Test 1: setCitations stores hits; getCitations returns them", () => {
    const hits = [
      makeCitationHit({ source_title: "Doc A" }),
      makeCitationHit({ source_title: "Doc B" }),
    ];
    useMemoryStore.getState().setCitations("msg-1", hits);

    const result = useMemoryStore.getState().getCitations("msg-1");
    expect(result).toHaveLength(2);
    expect(result[0]?.source_title).toBe("Doc A");
    expect(result[1]?.source_title).toBe("Doc B");
  });

  it("Test 2: setCitations with empty array clears citations for that message", () => {
    const hits = [makeCitationHit()];
    useMemoryStore.getState().setCitations("msg-1", hits);
    expect(useMemoryStore.getState().getCitations("msg-1")).toHaveLength(1);

    useMemoryStore.getState().setCitations("msg-1", []);
    expect(useMemoryStore.getState().getCitations("msg-1")).toHaveLength(0);
  });

  it("Test 3: getCitations for unknown id returns empty array (never undefined)", () => {
    const result = useMemoryStore.getState().getCitations("nonexistent-id");
    expect(result).toEqual([]);
    expect(Array.isArray(result)).toBe(true);
  });
});

// ---------------------------------------------------------------------------
// useMemoryStore — Entry management
// ---------------------------------------------------------------------------

describe("useMemoryStore — entries", () => {
  beforeEach(() => {
    useMemoryStore.getState().clearMemory();
  });

  it("Test 4: loadEntries replaces the entries array; getEntries returns them", () => {
    const entries = [
      makeEntry({ id: "e1", content: "First" }),
      makeEntry({ id: "e2", content: "Second" }),
    ];
    useMemoryStore.getState().loadEntries(entries);

    const result = useMemoryStore.getState().entries;
    expect(result).toHaveLength(2);
    expect(result[0]?.id).toBe("e1");
    expect(result[1]?.id).toBe("e2");
  });

  it("Test 5: addEntry appends to entries array", () => {
    const e1 = makeEntry({ id: "e1" });
    const e2 = makeEntry({ id: "e2" });
    useMemoryStore.getState().addEntry(e1);
    useMemoryStore.getState().addEntry(e2);

    const entries = useMemoryStore.getState().entries;
    expect(entries).toHaveLength(2);
    expect(entries[0]?.id).toBe("e1");
    expect(entries[1]?.id).toBe("e2");
  });

  it("Test 6: removeEntry removes by id; no-op if not found", () => {
    const e1 = makeEntry({ id: "e1" });
    const e2 = makeEntry({ id: "e2" });
    useMemoryStore.getState().loadEntries([e1, e2]);

    useMemoryStore.getState().removeEntry("e1");
    expect(useMemoryStore.getState().entries).toHaveLength(1);
    expect(useMemoryStore.getState().entries[0]?.id).toBe("e2");

    // No-op for nonexistent
    useMemoryStore.getState().removeEntry("nonexistent");
    expect(useMemoryStore.getState().entries).toHaveLength(1);
  });

  it("Test 7: updateEntry modifies content in place", () => {
    const entry = makeEntry({ id: "e1", content: "original content" });
    useMemoryStore.getState().loadEntries([entry]);

    useMemoryStore.getState().updateEntry("e1", "updated content");
    const updated = useMemoryStore.getState().entries[0];
    expect(updated?.content).toBe("updated content");
    expect(updated?.id).toBe("e1");
  });

  it("Test 8: setSearchQuery stores query; getFilteredEntries filters by content substring", () => {
    const entries = [
      makeEntry({ id: "e1", content: "React hooks tutorial" }),
      makeEntry({ id: "e2", content: "Rust async patterns" }),
      makeEntry({ id: "e3", content: "react component testing" }),
    ];
    useMemoryStore.getState().loadEntries(entries);

    useMemoryStore.getState().setSearchQuery("react");
    expect(useMemoryStore.getState().searchQuery).toBe("react");

    const filtered = useMemoryStore.getState().getFilteredEntries();
    expect(filtered).toHaveLength(2);

    const ids = filtered.map((e) => e.id);
    expect(ids).toContain("e1");
    expect(ids).toContain("e3");
  });
});

// ---------------------------------------------------------------------------
// showMemoryWriteToast
// ---------------------------------------------------------------------------

/** Recursively extract all text content from a React element tree. */
function extractText(node: unknown): string {
  if (node === null || node === undefined) return "";
  if (typeof node === "string") return node;
  if (typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(extractText).join("");
  if (
    typeof node === "object" &&
    node !== null &&
    "props" in node
  ) {
    const props = (node as { props: Record<string, unknown> }).props;
    const childText = extractText(props["children"]);
    return childText;
  }
  return "";
}

describe("showMemoryWriteToast", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("Test 9: calls toast.custom() with summary truncated to 48 chars", async () => {
    // Dynamic import so mock is in place
    const { showMemoryWriteToast } = await import("../../lib/memory-toast");
    const { toast } = await import("sonner");

    const longSummary = "A".repeat(60); // 60 chars, exceeds 48
    const onUndo = vi.fn();
    const onManage = vi.fn();

    showMemoryWriteToast(longSummary, onUndo, onManage);

    expect(toast.custom).toHaveBeenCalledTimes(1);

    // Verify duration option
    const callArgs = vi.mocked(toast.custom).mock.calls[0];
    expect(callArgs).toBeDefined();
    // Second argument should be options with duration: 6000
    const options = callArgs?.[1] as { duration?: number } | undefined;
    expect(options?.duration).toBe(6000);

    // Call the render function to get the JSX element and verify truncation
    const renderFn = callArgs?.[0] as ((id: string | number) => React.ReactElement) | undefined;
    expect(renderFn).toBeTypeOf("function");

    const element = renderFn!("test-toast-id");
    const textContent = extractText(element);

    // Must contain the truncated version (48 chars + "...")
    const expectedTruncated = "A".repeat(48) + "...";
    expect(textContent).toContain(expectedTruncated);
    // Must NOT contain the full 60-char string (proves truncation happened)
    expect(textContent).not.toContain("A".repeat(49));
  });

  it("Test 10: toast renders 'Saved: [summary]', 'Undo', 'Manage' copy", async () => {
    const { showMemoryWriteToast } = await import("../../lib/memory-toast");
    const { toast } = await import("sonner");

    const summary = "User prefers dark mode for coding";
    const onUndo = vi.fn();
    const onManage = vi.fn();

    showMemoryWriteToast(summary, onUndo, onManage);

    // Get the render function from the toast.custom call
    const renderFn = vi.mocked(toast.custom).mock.calls[0]?.[0] as
      | ((id: string | number) => React.ReactElement)
      | undefined;
    expect(renderFn).toBeDefined();

    // Call render fn to get JSX element
    const element = renderFn!("test-toast-id");
    const textContent = extractText(element);

    // Must contain the exact UI-SPEC copywriting contract strings
    expect(textContent).toContain("Saved:");
    expect(textContent).toContain(summary);
    expect(textContent).toContain("Undo");
    expect(textContent).toContain("Manage");
  });
});
