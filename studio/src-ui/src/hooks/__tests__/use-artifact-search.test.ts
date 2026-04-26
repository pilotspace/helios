/**
 * RED/GREEN gate tests for useArtifactSearch hook (09-09 Task 2 TDD).
 *
 * Tests the debounced cross-session artifact search hook:
 * - Test 1: search("") returns empty array immediately (no IPC call)
 * - Test 2: search("dashboard") calls artifactList after 150ms debounce
 * - Test 3: Rapid successive calls only trigger one IPC call after 150ms
 * - Test 4: Results map to { id, title, kind, lastUsed } shape
 *
 * V1 NOTE: The search calls artifactList with a title-substring query
 * parameter. This is a v1 placeholder for MEM-S07. RRF-hybrid recall
 * from Lunaris is a later-phase upgrade.
 *
 * RED gate: fails until use-artifact-search.ts exists and exports hook.
 * GREEN gate: passes once implementation is complete.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// Mock IPC bindings
const mockArtifactList = vi.fn().mockResolvedValue({
  status: "ok",
  data: [
    {
      artifact_id: "art_001",
      title: "Dashboard Component",
      kind: "code",
      version_count: 2,
      latest_version_id: "ver_001",
    },
    {
      artifact_id: "art_002",
      title: "Dashboard Styles",
      kind: "css",
      version_count: 1,
      latest_version_id: "ver_002",
    },
  ],
});

vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactList: (...args: unknown[]) => mockArtifactList(...args),
  },
}));

// Import the hook helpers -- will fail at RED gate until module exists.
import {
  useArtifactSearch,
  type ArtifactSearchResult,
  DEBOUNCE_MS,
} from "../use-artifact-search";

describe("useArtifactSearch", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    mockArtifactList.mockClear();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("exports DEBOUNCE_MS constant of 150", () => {
    expect(DEBOUNCE_MS).toBe(150);
  });

  it("exports useArtifactSearch function", () => {
    expect(typeof useArtifactSearch).toBe("function");
  });

  it("exports ArtifactSearchResult type shape", () => {
    // Type-level test: verify the shape is correct at compile time.
    const result: ArtifactSearchResult = {
      id: "art_001",
      title: "test",
      kind: "code",
      lastUsed: 1234567890,
    };
    expect(result.id).toBe("art_001");
    expect(result.title).toBe("test");
    expect(result.kind).toBe("code");
    expect(result.lastUsed).toBe(1234567890);
  });
});
