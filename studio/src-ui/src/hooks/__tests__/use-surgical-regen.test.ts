/**
 * TDD tests for useSurgicalRegen hook (Plan 08-06 Task 2).
 *
 * Tests the surgical regeneration logic:
 * - handleRewrite prefills composer with correct format including line numbers and selection
 * - handleExplain prefills composer with correct format
 * - hasSelection returns false when no selection in editor
 * - Line numbers are 1-indexed (Monaco uses 1-indexed lines)
 *
 * RED phase: all tests fail until use-surgical-regen.ts is implemented.
 * GREEN phase: all tests pass.
 *
 * @vitest-environment jsdom
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

// ---------------------------------------------------------------------------
// Mock @tauri-apps/api/core — jsdom has no Tauri runtime
// ---------------------------------------------------------------------------
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: vi.fn(),
}));

// ---------------------------------------------------------------------------
// Mock composer store — track setText calls for prefill
// ---------------------------------------------------------------------------
const mockSetText = vi.fn();
vi.mock("../../stores/composer-store", () => ({
  useComposerStore: Object.assign(
    (selector: (s: Record<string, unknown>) => unknown) =>
      selector({ setText: mockSetText, text: "" }),
    {
      getState: () => ({ setText: mockSetText, text: "" }),
    },
  ),
}));

// ---------------------------------------------------------------------------
// Mock artifact store — provide artifact title
// ---------------------------------------------------------------------------
vi.mock("../../stores/artifact-store", () => ({
  useArtifactStore: Object.assign(
    (selector: (s: Record<string, unknown>) => unknown) =>
      selector({
        tabs: [
          { artifactId: "art_001", title: "MyComponent.tsx", kind: "code", content: "line1\nline2\nline3\nline4\nline5" },
        ],
      }),
    {
      getState: () => ({
        tabs: [
          { artifactId: "art_001", title: "MyComponent.tsx", kind: "code", content: "line1\nline2\nline3\nline4\nline5" },
        ],
      }),
    },
  ),
}));

import {
  createSurgicalRegenController,
} from "../use-surgical-regen";

describe("useSurgicalRegen — core logic", () => {
  /** Mock Monaco editor with configurable selection. */
  function createMockEditor(selection: { startLine: number; endLine: number; text: string } | null) {
    return {
      getSelection: () =>
        selection
          ? {
              startLineNumber: selection.startLine,
              endLineNumber: selection.endLine,
              isEmpty: () => false,
            }
          : { startLineNumber: 1, endLineNumber: 1, isEmpty: () => true },
      getModel: () => ({
        getValueInRange: () => selection?.text ?? "",
      }),
    };
  }

  beforeEach(() => {
    vi.clearAllMocks();
  });

  // -------------------------------------------------------------------------
  // handleRewrite prefills composer with correct format
  // -------------------------------------------------------------------------
  it("handleRewrite prefills composer with line range and selected code", () => {
    const editor = createMockEditor({ startLine: 2, endLine: 4, text: "line2\nline3\nline4" });
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => editor,
    });

    controller.handleRewrite();

    expect(mockSetText).toHaveBeenCalledWith(
      expect.stringContaining("Rewrite lines 2-4 of MyComponent.tsx"),
    );
    expect(mockSetText).toHaveBeenCalledWith(
      expect.stringContaining("line2\nline3\nline4"),
    );
  });

  // -------------------------------------------------------------------------
  // handleExplain prefills composer with correct format
  // -------------------------------------------------------------------------
  it("handleExplain prefills composer with explanation prompt", () => {
    const editor = createMockEditor({ startLine: 1, endLine: 3, text: "line1\nline2\nline3" });
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => editor,
    });

    controller.handleExplain();

    expect(mockSetText).toHaveBeenCalledWith(
      expect.stringContaining("Explain this code from MyComponent.tsx, lines 1-3"),
    );
    expect(mockSetText).toHaveBeenCalledWith(
      expect.stringContaining("line1\nline2\nline3"),
    );
  });

  // -------------------------------------------------------------------------
  // hasSelection returns false when no selection
  // -------------------------------------------------------------------------
  it("hasSelection returns false when no selection in editor", () => {
    const editor = createMockEditor(null);
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => editor,
    });

    expect(controller.hasSelection()).toBe(false);
  });

  // -------------------------------------------------------------------------
  // hasSelection returns true when text is selected
  // -------------------------------------------------------------------------
  it("hasSelection returns true when text is selected", () => {
    const editor = createMockEditor({ startLine: 2, endLine: 4, text: "line2\nline3\nline4" });
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => editor,
    });

    expect(controller.hasSelection()).toBe(true);
  });

  // -------------------------------------------------------------------------
  // Line numbers are 1-indexed (Monaco convention)
  // -------------------------------------------------------------------------
  it("uses 1-indexed line numbers from Monaco", () => {
    const editor = createMockEditor({ startLine: 1, endLine: 1, text: "line1" });
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => editor,
    });

    controller.handleRewrite();

    // Should say "lines 1-1" not "lines 0-0"
    expect(mockSetText).toHaveBeenCalledWith(
      expect.stringContaining("Rewrite lines 1-1 of MyComponent.tsx"),
    );
  });

  // -------------------------------------------------------------------------
  // No-op when editor has no selection (safety check)
  // -------------------------------------------------------------------------
  it("handleRewrite is no-op when editor has no selection", () => {
    const editor = createMockEditor(null);
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => editor,
    });

    controller.handleRewrite();

    expect(mockSetText).not.toHaveBeenCalled();
  });

  // -------------------------------------------------------------------------
  // No-op when editor ref is null
  // -------------------------------------------------------------------------
  it("handleRewrite is no-op when editor is null", () => {
    const controller = createSurgicalRegenController({
      artifactId: "art_001",
      getEditor: () => null,
    });

    controller.handleRewrite();

    expect(mockSetText).not.toHaveBeenCalled();
  });
});
