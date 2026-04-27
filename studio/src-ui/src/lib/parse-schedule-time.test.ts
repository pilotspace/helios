import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";
import { parseScheduleTime } from "./parse-schedule-time";

describe("parseScheduleTime", () => {
  const NOW = new Date("2026-04-27T10:00:00.000Z").getTime();

  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  describe("relative: 'in X<unit>'", () => {
    it("parses 'in 30m' as 30 minutes from now", () => {
      const result = parseScheduleTime("in 30m");
      expect(result).toBe(NOW + 30 * 60 * 1000);
    });

    it("parses 'in 2h' as 2 hours from now", () => {
      const result = parseScheduleTime("in 2h");
      expect(result).toBe(NOW + 2 * 60 * 60 * 1000);
    });

    it("parses 'in 1d' as 24 hours from now", () => {
      const result = parseScheduleTime("in 1d");
      expect(result).toBe(NOW + 24 * 60 * 60 * 1000);
    });

    it("parses 'in 5s' as 5 seconds from now", () => {
      const result = parseScheduleTime("in 5s");
      expect(result).toBe(NOW + 5 * 1000);
    });

    it("is case-insensitive", () => {
      const result = parseScheduleTime("In 2H");
      expect(result).toBe(NOW + 2 * 60 * 60 * 1000);
    });

    it("handles extra whitespace", () => {
      const result = parseScheduleTime("  in   30m  ");
      expect(result).toBe(NOW + 30 * 60 * 1000);
    });

    it("parses 'in 90m' correctly (no rounding)", () => {
      const result = parseScheduleTime("in 90m");
      expect(result).toBe(NOW + 90 * 60 * 1000);
    });
  });

  describe("absolute: 'at HH:MM'", () => {
    it("parses 'at 14:30' as today 14:30 local time when in the future", () => {
      const result = parseScheduleTime("at 14:30");
      expect(result).not.toBeNull();
      const d = new Date(result!);
      expect(d.getHours()).toBe(14);
      expect(d.getMinutes()).toBe(30);
    });

    it("parses 'at 9:00' — if already past, schedules for tomorrow", () => {
      vi.setSystemTime(new Date("2026-04-27T15:00:00.000Z").getTime());
      const result = parseScheduleTime("at 9:00");
      expect(result).not.toBeNull();
      const d = new Date(result!);
      expect(d.getHours()).toBe(9);
      expect(d.getMinutes()).toBe(0);
      expect(d.getDate()).toBe(28);
    });

    it("handles 'at 0:00' (midnight)", () => {
      const result = parseScheduleTime("at 0:00");
      expect(result).not.toBeNull();
      const d = new Date(result!);
      expect(d.getHours()).toBe(0);
      expect(d.getMinutes()).toBe(0);
    });

    it("rejects 'at 25:00' (invalid hour)", () => {
      expect(parseScheduleTime("at 25:00")).toBeNull();
    });

    it("rejects 'at 12:60' (invalid minutes)", () => {
      expect(parseScheduleTime("at 12:60")).toBeNull();
    });
  });

  describe("invalid input", () => {
    it("returns null for empty string", () => {
      expect(parseScheduleTime("")).toBeNull();
    });

    it("returns null for plain text", () => {
      expect(parseScheduleTime("tomorrow")).toBeNull();
    });

    it("returns null for 'in' without a valid time unit", () => {
      expect(parseScheduleTime("in 30x")).toBeNull();
    });

    it("returns null for 'in 0m' (zero duration)", () => {
      expect(parseScheduleTime("in 0m")).toBeNull();
    });

    it("returns null for negative values", () => {
      expect(parseScheduleTime("in -5m")).toBeNull();
    });
  });
});
