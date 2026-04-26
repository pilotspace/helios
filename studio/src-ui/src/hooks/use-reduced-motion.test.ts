/**
 * TDD RED tests for useReducedMotion hook (Plan 13-01 Task 1).
 *
 * Tests cover:
 *   1. Returns true when prefers-reduced-motion: reduce is active
 *   2. Returns false when prefers-reduced-motion: reduce is not active
 *   3. Updates when the media query fires a "change" event at runtime
 *   4. Cleans up event listener on unmount (no memory leak)
 *
 * RED phase: tests fail until use-reduced-motion.ts is implemented.
 * GREEN phase: all tests pass.
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { renderHook, act } from "@testing-library/react";

// ---------------------------------------------------------------------------
// matchMedia mock factory
// ---------------------------------------------------------------------------
function makeMqlMock(matches: boolean) {
  const listeners: Array<(e: { matches: boolean }) => void> = [];
  const mql = {
    matches,
    media: "(prefers-reduced-motion: reduce)",
    addEventListener: vi.fn((_event: string, cb: (e: { matches: boolean }) => void) => {
      listeners.push(cb);
    }),
    removeEventListener: vi.fn((_event: string, cb: (e: { matches: boolean }) => void) => {
      const idx = listeners.indexOf(cb);
      if (idx !== -1) listeners.splice(idx, 1);
    }),
    // Trigger the "change" event manually from tests
    _trigger(newMatches: boolean) {
      mql.matches = newMatches;
      listeners.forEach((cb) => cb({ matches: newMatches }));
    },
    _listeners: listeners,
  };
  return mql;
}

let mockMql: ReturnType<typeof makeMqlMock>;

beforeEach(() => {
  // Default: reduced motion NOT active
  mockMql = makeMqlMock(false);
  vi.stubGlobal("matchMedia", vi.fn(() => mockMql));
});

afterEach(() => {
  vi.unstubAllGlobals();
});

// ---------------------------------------------------------------------------
// Import the hook — this will fail during RED because file doesn't exist yet
// ---------------------------------------------------------------------------
import { useReducedMotion } from "./use-reduced-motion";

describe("useReducedMotion", () => {
  it("returns true when prefers-reduced-motion: reduce matches (active)", () => {
    mockMql = makeMqlMock(true);
    vi.stubGlobal("matchMedia", vi.fn(() => mockMql));

    const { result } = renderHook(() => useReducedMotion());
    expect(result.current).toBe(true);
  });

  it("returns false when prefers-reduced-motion: reduce does not match (inactive)", () => {
    mockMql = makeMqlMock(false);
    vi.stubGlobal("matchMedia", vi.fn(() => mockMql));

    const { result } = renderHook(() => useReducedMotion());
    expect(result.current).toBe(false);
  });

  it("updates to true when media query fires change event with matches=true", () => {
    mockMql = makeMqlMock(false);
    vi.stubGlobal("matchMedia", vi.fn(() => mockMql));

    const { result } = renderHook(() => useReducedMotion());
    expect(result.current).toBe(false);

    act(() => {
      mockMql._trigger(true);
    });

    expect(result.current).toBe(true);
  });

  it("updates to false when media query fires change event with matches=false", () => {
    mockMql = makeMqlMock(true);
    vi.stubGlobal("matchMedia", vi.fn(() => mockMql));

    const { result } = renderHook(() => useReducedMotion());
    expect(result.current).toBe(true);

    act(() => {
      mockMql._trigger(false);
    });

    expect(result.current).toBe(false);
  });

  it("removes event listener on unmount (no memory leak)", () => {
    mockMql = makeMqlMock(false);
    vi.stubGlobal("matchMedia", vi.fn(() => mockMql));

    const { unmount } = renderHook(() => useReducedMotion());
    expect(mockMql.addEventListener).toHaveBeenCalledOnce();

    unmount();

    expect(mockMql.removeEventListener).toHaveBeenCalledOnce();
    // After unmount the internal listeners array should be empty
    expect(mockMql._listeners).toHaveLength(0);
  });
});
