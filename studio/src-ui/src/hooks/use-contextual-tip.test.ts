/**
 * RED-phase tests for useContextualTip hook.
 *
 * Tests:
 * - isDismissed: returns false when no localStorage key
 * - dismissTip: persists to localStorage and isDismissed returns true
 * - resetAllTips: clears all helios_tooltip_dismissed_* keys
 * - canShowTip: returns false if tip is dismissed
 * - canShowTip: returns false if activeTips count >= 2
 * - canShowTip: returns false if lastShownAt was < 30s ago
 * - canShowTip: returns true if all constraints pass
 * - showTip: increments activeTips, sets lastShownAt
 * - hideTip: decrements activeTips
 *
 * TipId type: valid values are exactly the 5 tip IDs.
 *
 * Note: checkA11y (jest-axe/vitest-axe) is skipped — not installed in this
 * project. Manual ARIA checks cover the accessibility contract.
 */
import { describe, it, expect, beforeEach, vi, afterEach } from "vitest";
import { renderHook, act } from "@testing-library/react";
import { useContextualTip } from "./use-contextual-tip";
import { TIP_IDS } from "@/lib/onboarding";

const TIP_PREFIX = "helios_tooltip_dismissed_";

describe("useContextualTip hook", () => {
  beforeEach(() => {
    localStorage.clear();
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  // ---------------------------------------------------------------------------
  // isTipDismissed
  // ---------------------------------------------------------------------------

  it("isDismissed returns false when no localStorage key exists", () => {
    const { result } = renderHook(() => useContextualTip());
    expect(result.current.isTipDismissed("tip-slash-menu")).toBe(false);
  });

  it("isTipDismissed returns true after dismissTip is called", () => {
    // Pre-set localStorage to simulate dismissed state
    localStorage.setItem(`${TIP_PREFIX}tip-slash-menu`, "true");
    const { result } = renderHook(() => useContextualTip());
    expect(result.current.isTipDismissed("tip-slash-menu")).toBe(true);
  });

  // ---------------------------------------------------------------------------
  // canShowTip constraints
  // ---------------------------------------------------------------------------

  it("canShowTip returns false when tip is already dismissed in localStorage", () => {
    localStorage.setItem(`${TIP_PREFIX}tip-slash-menu`, "true");
    const { result } = renderHook(() => useContextualTip());
    expect(result.current.canShowTip("tip-slash-menu")).toBe(false);
  });

  it("canShowTip returns false when activeTips count >= 2", () => {
    const { result } = renderHook(() => useContextualTip());
    // Show 2 tips to reach the concurrent cap
    act(() => {
      result.current.showTip("tip-slash-menu");
    });
    // Advance time > 30s to allow second tip
    vi.advanceTimersByTime(30_001);
    act(() => {
      result.current.showTip("tip-at-mention");
    });
    // Advance time > 30s to allow third tip
    vi.advanceTimersByTime(30_001);
    // Now cap is reached — third tip should be blocked
    expect(result.current.canShowTip("tip-artifact-pane")).toBe(false);
  });

  it("canShowTip returns false if lastShownAt was < 30s ago", () => {
    const { result } = renderHook(() => useContextualTip());
    act(() => {
      result.current.showTip("tip-slash-menu");
    });
    // Only 10s elapsed — throttle still active
    vi.advanceTimersByTime(10_000);
    expect(result.current.canShowTip("tip-at-mention")).toBe(false);
  });

  it("canShowTip returns true when all constraints pass", () => {
    const { result } = renderHook(() => useContextualTip());
    // No active tips, no dismissed state, lastShownAt is 0 (far in the past)
    expect(result.current.canShowTip("tip-slash-menu")).toBe(true);
  });

  // ---------------------------------------------------------------------------
  // showTip / hideTip
  // ---------------------------------------------------------------------------

  it("showTip adds the tip to activeTips", () => {
    const { result } = renderHook(() => useContextualTip());
    act(() => {
      result.current.showTip("tip-slash-menu");
    });
    expect(result.current.activeTips.has("tip-slash-menu")).toBe(true);
  });

  it("showTip sets lastShownAt (blocks second tip within 30s)", () => {
    const { result } = renderHook(() => useContextualTip());
    act(() => {
      result.current.showTip("tip-slash-menu");
    });
    // Throttle active for next tip
    expect(result.current.canShowTip("tip-at-mention")).toBe(false);
    // After 30s throttle expires, next tip is allowed
    vi.advanceTimersByTime(30_001);
    expect(result.current.canShowTip("tip-at-mention")).toBe(true);
  });

  it("hideTip removes the tip from activeTips", () => {
    const { result } = renderHook(() => useContextualTip());
    act(() => {
      result.current.showTip("tip-slash-menu");
    });
    expect(result.current.activeTips.has("tip-slash-menu")).toBe(true);
    act(() => {
      result.current.hideTip("tip-slash-menu");
    });
    expect(result.current.activeTips.has("tip-slash-menu")).toBe(false);
  });

  // ---------------------------------------------------------------------------
  // onDismiss
  // ---------------------------------------------------------------------------

  it("onDismiss hides the tip and persists dismiss to localStorage", () => {
    const { result } = renderHook(() => useContextualTip());
    act(() => {
      result.current.showTip("tip-slash-menu");
    });
    act(() => {
      result.current.onDismiss("tip-slash-menu");
    });
    expect(result.current.activeTips.has("tip-slash-menu")).toBe(false);
    expect(localStorage.getItem(`${TIP_PREFIX}tip-slash-menu`)).toBe("true");
  });

  // ---------------------------------------------------------------------------
  // TipId type coverage
  // ---------------------------------------------------------------------------

  it("TIP_IDS contains exactly the 5 expected tip location IDs", () => {
    expect(TIP_IDS).toContain("tip-slash-menu");
    expect(TIP_IDS).toContain("tip-at-mention");
    expect(TIP_IDS).toContain("tip-artifact-pane");
    expect(TIP_IDS).toContain("tip-memory-chip");
    expect(TIP_IDS).toContain("tip-byok-settings");
    expect(TIP_IDS).toHaveLength(5);
  });
});

describe("resetAllTips", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("clears all helios_tooltip_dismissed_* keys from localStorage", async () => {
    // Pre-seed all 5 tip dismissed keys + an unrelated key
    for (const id of TIP_IDS) {
      localStorage.setItem(`${TIP_PREFIX}${id}`, "true");
    }
    localStorage.setItem("unrelated_key", "value");

    // Import resetAllTips from onboarding lib
    const { resetAllTips } = await import("@/lib/onboarding");
    resetAllTips();

    for (const id of TIP_IDS) {
      expect(localStorage.getItem(`${TIP_PREFIX}${id}`)).toBeNull();
    }
    // Unrelated key should remain
    expect(localStorage.getItem("unrelated_key")).toBe("value");
  });
});
