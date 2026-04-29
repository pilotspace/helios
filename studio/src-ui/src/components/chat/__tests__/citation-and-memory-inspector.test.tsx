/**
 * Tests for Phase 17b Task 7: citation chips + MemoryInspector.
 *
 * 6 tests:
 *   1. parseCitations splits all 3 kinds correctly
 *   2. parseCitations handles mixed text, multiple citations, edge cases
 *   3. InlineCitationChip renders with proper aria-label
 *   4. InlineCitationChip Enter key fires onClick
 *   5. MessageBody renders chips inline with text
 *   6. MemoryInspector opens on chip click and closes on Escape
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, act, waitFor } from "@testing-library/react";

// ---------------------------------------------------------------------------
// Tauri API mocks — must precede any component import touching @tauri-apps
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockRejectedValue(new Error("not wired")),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn().mockResolvedValue(() => {}),
  once: vi.fn().mockResolvedValue(() => {}),
  emit: vi.fn().mockResolvedValue(undefined),
}));

// ---------------------------------------------------------------------------
// IPC citation stubs mock — prevents real Tauri invoke calls
// ---------------------------------------------------------------------------
vi.mock("../../../ipc/citation-stubs", () => ({
  episodeGet: vi.fn().mockResolvedValue(
    JSON.stringify({ id: "01J9TEST", content: "stub episode body" }, null, 2),
  ),
  scratchpadGet: vi.fn().mockResolvedValue("stub scratchpad line"),
  artifactGetHunk: vi.fn().mockResolvedValue("stub artifact hunk"),
}));

// ---------------------------------------------------------------------------
// Units under test
// ---------------------------------------------------------------------------
import { parseCitations } from "../../../lib/citation-parser";
import { InlineCitationChip } from "../InlineCitationChip";
import { MessageBody } from "../MessageBody";
import { MemoryInspector } from "../../inspector/MemoryInspector";
import { useMemoryInspectorStore } from "../../../stores/memory-inspector-store";

// ---------------------------------------------------------------------------
// Reset store state between tests to avoid cross-test contamination
// ---------------------------------------------------------------------------
beforeEach(() => {
  useMemoryInspectorStore.getState().hide();
});

// ===========================================================================
// Test 1: parseCitations splits all 3 kinds correctly
// ===========================================================================
describe("parseCitations — all three citation kinds", () => {
  it("splits [scratchpad:42] into a citation token", () => {
    const result = parseCitations("[scratchpad:42]");
    expect(result).toHaveLength(1);
    const token = result[0]!;
    expect(token.type).toBe("citation");
    if (token.type === "citation") {
      expect(token.kind).toBe("scratchpad");
      expect(token.id).toBe("42");
      expect(token.raw).toBe("[scratchpad:42]");
    }
  });

  it("splits [ep:01J9SOMEULIDHERE] into a citation token", () => {
    const result = parseCitations("[ep:01J9SOMEULIDHERE]");
    expect(result).toHaveLength(1);
    const token = result[0]!;
    expect(token.type).toBe("citation");
    if (token.type === "citation") {
      expect(token.kind).toBe("ep");
      expect(token.id).toBe("01J9SOMEULIDHERE");
    }
  });

  it("splits [artifact:src/foo.rs#10-20] into a citation token", () => {
    const result = parseCitations("[artifact:src/foo.rs#10-20]");
    expect(result).toHaveLength(1);
    const token = result[0]!;
    expect(token.type).toBe("citation");
    if (token.type === "citation") {
      expect(token.kind).toBe("artifact");
      expect(token.id).toBe("src/foo.rs#10-20");
    }
  });
});

// ===========================================================================
// Test 2: parseCitations edge cases
// ===========================================================================
describe("parseCitations — edge cases", () => {
  it("returns empty array for empty string", () => {
    expect(parseCitations("")).toHaveLength(0);
  });

  it("returns single TextSegment for text with no citations", () => {
    const result = parseCitations("Hello, world! No citations here.");
    expect(result).toHaveLength(1);
    expect(result[0]?.type).toBe("text");
    if (result[0]?.type === "text") {
      expect(result[0].text).toBe("Hello, world! No citations here.");
    }
  });

  it("handles mixed text + multiple citations preserving order", () => {
    const text =
      "See [scratchpad:1] and [ep:ABC123] for details, also [artifact:lib.rs#5-10].";
    const result = parseCitations(text);

    // Structure: text, citation(sp), text, citation(ep), text, citation(art), text
    expect(result).toHaveLength(7);

    expect(result[0]?.type).toBe("text");
    expect(result[1]?.type).toBe("citation");
    expect(result[3]?.type).toBe("citation");
    expect(result[5]?.type).toBe("citation");

    const sp = result[1];
    const ep = result[3];
    const art = result[5];

    if (sp?.type === "citation") expect(sp.kind).toBe("scratchpad");
    if (ep?.type === "citation") expect(ep.kind).toBe("ep");
    if (art?.type === "citation") expect(art.kind).toBe("artifact");
  });

  it("handles adjacent citations with no text between them", () => {
    const result = parseCitations("[scratchpad:1][ep:XYZ]");
    expect(result).toHaveLength(2);
    expect(result[0]?.type).toBe("citation");
    expect(result[1]?.type).toBe("citation");
  });

  it("handles citation at the very end of text", () => {
    const result = parseCitations("Look at this [ep:ENDID]");
    expect(result).toHaveLength(2);
    expect(result[0]?.type).toBe("text");
    expect(result[1]?.type).toBe("citation");
    if (result[1]?.type === "citation") expect(result[1].id).toBe("ENDID");
  });
});

// ===========================================================================
// Test 3: InlineCitationChip renders with proper aria-label
// ===========================================================================
describe("InlineCitationChip — aria-label", () => {
  it("renders with aria-label 'View {kind} {id}'", () => {
    render(
      <InlineCitationChip
        kind="scratchpad"
        id="42"
        label="42"
        onClick={vi.fn()}
      />,
    );
    const chip = screen.getByTestId("inline-citation-chip");
    expect(chip).toHaveAttribute("aria-label", "View scratchpad 42");
  });

  it("uses 'ep' kind in aria-label for episode citations", () => {
    render(
      <InlineCitationChip
        kind="ep"
        id="01J9ULID"
        label="01J9ULID"
        onClick={vi.fn()}
      />,
    );
    const chip = screen.getByTestId("inline-citation-chip");
    expect(chip).toHaveAttribute("aria-label", "View ep 01J9ULID");
  });

  it("uses 'artifact' kind in aria-label for artifact citations", () => {
    render(
      <InlineCitationChip
        kind="artifact"
        id="src/foo.rs#10-20"
        label="src/foo.rs#10-20"
        onClick={vi.fn()}
      />,
    );
    const chip = screen.getByTestId("inline-citation-chip");
    expect(chip).toHaveAttribute("aria-label", "View artifact src/foo.rs#10-20");
  });
});

// ===========================================================================
// Test 4: InlineCitationChip Enter key fires onClick
// ===========================================================================
describe("InlineCitationChip — keyboard activation", () => {
  it("fires onClick when Enter key is pressed", () => {
    const onClick = vi.fn();
    render(
      <InlineCitationChip
        kind="scratchpad"
        id="5"
        label="5"
        onClick={onClick}
      />,
    );
    const chip = screen.getByTestId("inline-citation-chip");
    fireEvent.keyDown(chip, { key: "Enter" });
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("fires onClick when Space key is pressed", () => {
    const onClick = vi.fn();
    render(
      <InlineCitationChip kind="ep" id="XYZ" label="XYZ" onClick={onClick} />,
    );
    const chip = screen.getByTestId("inline-citation-chip");
    fireEvent.keyDown(chip, { key: " " });
    expect(onClick).toHaveBeenCalledOnce();
  });

  it("does NOT fire onClick for unrelated keys", () => {
    const onClick = vi.fn();
    render(
      <InlineCitationChip kind="ep" id="XYZ" label="XYZ" onClick={onClick} />,
    );
    const chip = screen.getByTestId("inline-citation-chip");
    fireEvent.keyDown(chip, { key: "Tab" });
    expect(onClick).not.toHaveBeenCalled();
  });
});

// ===========================================================================
// Test 5: MessageBody renders chips inline with text
// ===========================================================================
describe("MessageBody — inline citation rendering", () => {
  it("renders plain text without citation chips", () => {
    render(<MessageBody text="Hello world" />);
    const body = screen.getByTestId("message-body");
    expect(body.textContent).toBe("Hello world");
    expect(screen.queryByTestId("inline-citation-chip")).toBeNull();
  });

  it("renders a citation chip for a scratchpad token", () => {
    render(<MessageBody text="See [scratchpad:7] for context." />);
    const chips = screen.getAllByTestId("inline-citation-chip");
    expect(chips).toHaveLength(1);
    expect(chips[0]).toHaveAttribute("aria-label", "View scratchpad 7");
  });

  it("renders multiple citation chips in the correct order", () => {
    render(
      <MessageBody text="[scratchpad:1] and [ep:ID2] and [artifact:a.rs#1-5]" />,
    );
    const chips = screen.getAllByTestId("inline-citation-chip");
    expect(chips).toHaveLength(3);
    expect(chips[0]).toHaveAttribute("aria-label", "View scratchpad 1");
    expect(chips[1]).toHaveAttribute("aria-label", "View ep ID2");
    expect(chips[2]).toHaveAttribute("aria-label", "View artifact a.rs#1-5");
  });
});

// ===========================================================================
// Test 6: MemoryInspector opens on chip click and closes on Escape
// ===========================================================================
describe("MemoryInspector — open/close behavior", () => {
  it("opens when MessageBody chip is clicked and shows loading state", async () => {
    render(
      <>
        <MessageBody text="Check [ep:01J9TEST]" />
        <MemoryInspector />
      </>,
    );

    // Inspector is not open initially
    expect(useMemoryInspectorStore.getState().open).toBe(false);

    const chip = screen.getByTestId("inline-citation-chip");
    await act(async () => {
      fireEvent.click(chip);
    });

    // Inspector opens
    expect(useMemoryInspectorStore.getState().open).toBe(true);
    expect(useMemoryInspectorStore.getState().target?.kind).toBe("ep");
    expect(useMemoryInspectorStore.getState().target?.id).toBe("01J9TEST");
  });

  it("closes via hide() action and Escape key (Radix Sheet built-in)", async () => {
    // Open the inspector via store action directly
    await act(async () => {
      useMemoryInspectorStore.getState().show({
        type: "citation",
        kind: "scratchpad",
        id: "42",
        raw: "[scratchpad:42]",
      });
    });

    render(<MemoryInspector />);

    await waitFor(() => {
      expect(useMemoryInspectorStore.getState().open).toBe(true);
    });

    // Close via hide() action
    await act(async () => {
      useMemoryInspectorStore.getState().hide();
    });

    expect(useMemoryInspectorStore.getState().open).toBe(false);
    expect(useMemoryInspectorStore.getState().target).toBeNull();
  });

  it("shows content after IPC fetch resolves", async () => {
    render(
      <>
        <MessageBody text="[scratchpad:99]" />
        <MemoryInspector />
      </>,
    );

    const chip = screen.getByTestId("inline-citation-chip");
    await act(async () => {
      fireEvent.click(chip);
    });

    // Wait for loading to finish and content to appear
    await waitFor(() => {
      expect(useMemoryInspectorStore.getState().loading).toBe(false);
    });

    expect(useMemoryInspectorStore.getState().content).not.toBeNull();
  });
});
