/**
 * RED/GREEN gate tests for useVersionHistory hook (08-04 Task 1 TDD).
 *
 * Tests the pure logic helpers exported from use-version-history.ts:
 * - splitVersions: partitions versions into recent (last 5) and older
 * - mapVersionResponse: converts VersionInfoResponse to VersionInfo
 * - formatVersionLabel: produces "v{N}" or "v{N} (you)" or named label
 * - truncateName: enforces 32-char max with ellipsis
 *
 * These are non-React tests (no @testing-library).
 * The hook's React wiring (useEffect, useState) is covered by store-level
 * tests that verify the store mutations the hook delegates to.
 *
 * RED gate: fails until use-version-history.ts exists and exports helpers.
 * GREEN gate: passes once implementation is complete.
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import type { VersionInfo } from "../../stores/artifact-store";

// Mock IPC bindings
const mockArtifactVersions = vi
  .fn()
  .mockResolvedValue({ status: "ok", data: [] });
const mockArtifactGetVersion = vi
  .fn()
  .mockResolvedValue({
    status: "ok",
    data: {
      artifact_id: "art_1",
      kind: "code",
      title: "test",
      content: "hello",
      version_id: "ver_1",
      version_number: 1,
      created_by: "agent",
    },
  });

vi.mock("../../ipc/bindings", () => ({
  commands: {
    artifactVersions: (...args: unknown[]) => mockArtifactVersions(...args),
    artifactGetVersion: (...args: unknown[]) => mockArtifactGetVersion(...args),
    artifactGet: vi.fn().mockResolvedValue({
      status: "ok",
      data: {
        artifact_id: "art_mock",
        kind: "code",
        title: "Mock",
        content: "mock content",
        version_id: "ver_mock",
        version_number: 1,
        created_by: "agent",
      },
    }),
  },
}));

// Import helpers (will fail at RED gate -- module doesn't exist yet)
import {
  splitVersions,
  mapVersionResponse,
  formatVersionLabel,
  truncateName,
} from "../use-version-history";

// ---------------------------------------------------------------------------
// Test data
// ---------------------------------------------------------------------------

function makeVersion(n: number, overrides?: Partial<VersionInfo>): VersionInfo {
  return {
    version_id: `ver_${n}`,
    version_number: n,
    created_by: "agent",
    created_at: `2026-04-25T10:0${n}:00Z`,
    description: null,
    name: null,
    ...overrides,
  };
}

// ---------------------------------------------------------------------------
// splitVersions
// ---------------------------------------------------------------------------

describe("splitVersions", () => {
  it("returns all as recent when 5 or fewer versions", () => {
    const versions = [makeVersion(1), makeVersion(2), makeVersion(3)];
    const { recent, older } = splitVersions(versions, 5);
    expect(recent).toHaveLength(3);
    expect(older).toHaveLength(0);
  });

  it("splits at 5 for larger lists, recent = last 5", () => {
    const versions = Array.from({ length: 7 }, (_, i) => makeVersion(i + 1));
    const { recent, older } = splitVersions(versions, 5);
    expect(recent).toHaveLength(5);
    expect(older).toHaveLength(2);
    // Recent should be versions 3-7 (last 5)
    expect(recent[0]?.version_number).toBe(3);
    expect(recent[4]?.version_number).toBe(7);
    // Older should be versions 1-2
    expect(older[0]?.version_number).toBe(1);
    expect(older[1]?.version_number).toBe(2);
  });

  it("returns empty arrays for empty input", () => {
    const { recent, older } = splitVersions([], 5);
    expect(recent).toHaveLength(0);
    expect(older).toHaveLength(0);
  });

  it("handles exactly 5 versions (all recent, no older)", () => {
    const versions = Array.from({ length: 5 }, (_, i) => makeVersion(i + 1));
    const { recent, older } = splitVersions(versions, 5);
    expect(recent).toHaveLength(5);
    expect(older).toHaveLength(0);
  });

  it("handles single version", () => {
    const { recent, older } = splitVersions([makeVersion(1)], 5);
    expect(recent).toHaveLength(1);
    expect(older).toHaveLength(0);
  });
});

// ---------------------------------------------------------------------------
// mapVersionResponse
// ---------------------------------------------------------------------------

describe("mapVersionResponse", () => {
  it("maps VersionInfoResponse to VersionInfo with name: null", () => {
    const response = {
      version_id: "ver_1",
      version_number: 1,
      created_by: "agent",
      created_at: "2026-04-25T10:00:00Z",
      description: "initial",
    };
    const result = mapVersionResponse(response);
    expect(result.version_id).toBe("ver_1");
    expect(result.version_number).toBe(1);
    expect(result.created_by).toBe("agent");
    expect(result.created_at).toBe("2026-04-25T10:00:00Z");
    expect(result.description).toBe("initial");
    expect(result.name).toBeNull();
  });

  it("preserves all original fields", () => {
    const response = {
      version_id: "ver_5",
      version_number: 5,
      created_by: "user",
      created_at: "2026-04-25T15:30:00Z",
      description: null,
    };
    const result = mapVersionResponse(response);
    expect(result.version_number).toBe(5);
    expect(result.created_by).toBe("user");
    expect(result.description).toBeNull();
    expect(result.name).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// formatVersionLabel
// ---------------------------------------------------------------------------

describe("formatVersionLabel", () => {
  it('returns "v{N}" for agent-created version without name', () => {
    const v = makeVersion(3);
    expect(formatVersionLabel(v)).toBe("v3");
  });

  it('returns "v{N} (you)" for user-created version without name', () => {
    const v = makeVersion(4, { created_by: "user" });
    expect(formatVersionLabel(v)).toBe("v4 (you)");
  });

  it("returns name when version has a name", () => {
    const v = makeVersion(2, { name: "My checkpoint" });
    expect(formatVersionLabel(v)).toBe("My checkpoint");
  });

  it("truncates name longer than 32 chars with ellipsis", () => {
    const longName = "A".repeat(40);
    const v = makeVersion(1, { name: longName });
    const label = formatVersionLabel(v);
    expect(label.length).toBeLessThanOrEqual(35); // 32 + "..."
    expect(label.endsWith("...")).toBe(true);
  });

  it("does not truncate name at exactly 32 chars", () => {
    const name32 = "A".repeat(32);
    const v = makeVersion(1, { name: name32 });
    expect(formatVersionLabel(v)).toBe(name32);
  });
});

// ---------------------------------------------------------------------------
// truncateName
// ---------------------------------------------------------------------------

describe("truncateName", () => {
  it("returns name unchanged when within limit", () => {
    expect(truncateName("short", 32)).toBe("short");
  });

  it("truncates and appends ellipsis when over limit", () => {
    const long = "A".repeat(40);
    const result = truncateName(long, 32);
    expect(result).toBe("A".repeat(32) + "...");
  });

  it("handles empty string", () => {
    expect(truncateName("", 32)).toBe("");
  });

  it("handles exact boundary (no truncation at exactly 32)", () => {
    const exact = "B".repeat(32);
    expect(truncateName(exact, 32)).toBe(exact);
  });
});
