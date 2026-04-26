/**
 * RED-phase tests for lib/onboarding.ts pure functions.
 *
 * Tests:
 * - getGreeting() time-boundary correctness per UI-SPEC Section J:
 *   05:00–11:59 → "Good morning"
 *   12:00–17:59 → "Good afternoon"
 *   18:00–21:59 → "Good evening"
 *   22:00–04:59 → "Good evening"
 * - hasBeenCelebrated() reads localStorage gate
 * - markCelebrated() sets localStorage gate
 */
import { describe, it, expect, beforeEach, vi } from "vitest";
import {
  getGreeting,
  hasBeenCelebrated,
  markCelebrated,
} from "./onboarding";

describe("getGreeting(hour)", () => {
  it("returns 'Good morning' for hour=5 (lower morning boundary)", () => {
    expect(getGreeting(5)).toBe("Good morning");
  });

  it("returns 'Good morning' for hour=11 (upper morning boundary)", () => {
    expect(getGreeting(11)).toBe("Good morning");
  });

  it("returns 'Good afternoon' for hour=12 (lower afternoon boundary)", () => {
    expect(getGreeting(12)).toBe("Good afternoon");
  });

  it("returns 'Good afternoon' for hour=17 (upper afternoon boundary)", () => {
    expect(getGreeting(17)).toBe("Good afternoon");
  });

  it("returns 'Good evening' for hour=18 (lower evening boundary)", () => {
    expect(getGreeting(18)).toBe("Good evening");
  });

  it("returns 'Good evening' for hour=21 (late evening)", () => {
    expect(getGreeting(21)).toBe("Good evening");
  });

  it("returns 'Good evening' for hour=22 (late night)", () => {
    expect(getGreeting(22)).toBe("Good evening");
  });

  it("returns 'Good evening' for hour=4 (pre-dawn)", () => {
    expect(getGreeting(4)).toBe("Good evening");
  });

  it("returns 'Good evening' for hour=0 (midnight)", () => {
    expect(getGreeting(0)).toBe("Good evening");
  });
});

describe("hasBeenCelebrated()", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("returns false when localStorage is empty", () => {
    expect(hasBeenCelebrated()).toBe(false);
  });

  it("returns true when helios_first_artifact_celebrated=true is set", () => {
    localStorage.setItem("helios_first_artifact_celebrated", "true");
    expect(hasBeenCelebrated()).toBe(true);
  });

  it("returns false when value is some other string (not 'true')", () => {
    localStorage.setItem("helios_first_artifact_celebrated", "1");
    expect(hasBeenCelebrated()).toBe(false);
  });
});

describe("markCelebrated()", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("sets localStorage item so subsequent hasBeenCelebrated() returns true", () => {
    expect(hasBeenCelebrated()).toBe(false);
    markCelebrated();
    expect(hasBeenCelebrated()).toBe(true);
  });

  it("sets helios_first_artifact_celebrated to 'true' in localStorage", () => {
    markCelebrated();
    expect(localStorage.getItem("helios_first_artifact_celebrated")).toBe(
      "true",
    );
  });
});
