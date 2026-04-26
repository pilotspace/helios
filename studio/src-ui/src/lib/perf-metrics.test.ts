/**
 * Unit tests for lib/perf-metrics.ts
 *
 * Covers:
 * - percentile() pure function: edge cases (n=0, n=1), p50/p95 math,
 *   unsorted input, boundary values.
 * - PerfMetrics singleton: startMark/endMark, record(), getSamples(),
 *   getReport() structure, ring-buffer cap, reset().
 */
import { describe, it, expect, beforeEach } from "vitest";
import { percentile, PerfMetrics, METRIC_NAMES } from "./perf-metrics";

// ---------------------------------------------------------------------------
// percentile() pure function
// ---------------------------------------------------------------------------

describe("percentile()", () => {
  it("returns null for an empty array", () => {
    expect(percentile([], 50)).toBeNull();
  });

  it("returns the single value for n=1 at any percentile", () => {
    expect(percentile([42], 0)).toBe(42);
    expect(percentile([42], 50)).toBe(42);
    expect(percentile([42], 100)).toBe(42);
  });

  it("computes p50 correctly for an even-count sorted array", () => {
    // sorted: [1,2,3,4]  n=4  idx = ceil(50/100*4)-1 = ceil(2)-1 = 1  → 2
    expect(percentile([1, 2, 3, 4], 50)).toBe(2);
  });

  it("computes p50 correctly for an odd-count sorted array", () => {
    // sorted: [10,20,30,40,50]  n=5  idx = ceil(2.5)-1 = 3-1=2 → 30
    expect(percentile([10, 20, 30, 40, 50], 50)).toBe(30);
  });

  it("computes p95 for a larger array", () => {
    // 20 values: [1..20], n=20, idx=ceil(0.95*20)-1=ceil(19)-1=18 → sorted[18]=19
    const samples = Array.from({ length: 20 }, (_, i) => i + 1);
    expect(percentile(samples, 95)).toBe(19);
  });

  it("handles unsorted input (sorts internally)", () => {
    // [3,1,4,1,5,9,2,6] sorted → [1,1,2,3,4,5,6,9]
    // n=8, p50: idx=ceil(4)-1=3 → 3
    expect(percentile([3, 1, 4, 1, 5, 9, 2, 6], 50)).toBe(3);
  });

  it("returns first element for p=0", () => {
    // idx = ceil(0) - 1 = -1 → clamped to 0
    expect(percentile([10, 20, 30], 0)).toBe(10);
  });

  it("returns last element for p=100", () => {
    // idx = ceil(3) - 1 = 2 → last element
    expect(percentile([10, 20, 30], 100)).toBe(30);
  });

  it("returns correct p50 for 100-sample sequence", () => {
    // [1..100] sorted, p50: idx=ceil(50)-1=49 → value=50
    const samples = Array.from({ length: 100 }, (_, i) => i + 1);
    expect(percentile(samples, 50)).toBe(50);
  });

  it("does not mutate the input array", () => {
    const input = [3, 1, 2];
    percentile(input, 50);
    expect(input).toEqual([3, 1, 2]);
  });
});

// ---------------------------------------------------------------------------
// PerfMetrics singleton
// ---------------------------------------------------------------------------

describe("PerfMetrics", () => {
  // Reset state before each test to avoid cross-test contamination
  beforeEach(() => {
    PerfMetrics.reset();
  });

  // --- record() ---

  it("stores a sample via record()", () => {
    PerfMetrics.record(METRIC_NAMES.TTFT, 250);
    expect(PerfMetrics.getSamples(METRIC_NAMES.TTFT)).toEqual([250]);
  });

  it("ignores negative durations from record()", () => {
    PerfMetrics.record(METRIC_NAMES.TTFT, -1);
    expect(PerfMetrics.getSamples(METRIC_NAMES.TTFT)).toHaveLength(0);
  });

  it("accumulates multiple records for the same metric", () => {
    PerfMetrics.record(METRIC_NAMES.TTFT, 100);
    PerfMetrics.record(METRIC_NAMES.TTFT, 200);
    PerfMetrics.record(METRIC_NAMES.TTFT, 300);
    expect(PerfMetrics.getSamples(METRIC_NAMES.TTFT)).toEqual([100, 200, 300]);
  });

  it("keeps metrics independent", () => {
    PerfMetrics.record(METRIC_NAMES.TTFT, 100);
    PerfMetrics.record(METRIC_NAMES.ARTIFACT_PANE_OPEN, 50);
    expect(PerfMetrics.getSamples(METRIC_NAMES.TTFT)).toEqual([100]);
    expect(PerfMetrics.getSamples(METRIC_NAMES.ARTIFACT_PANE_OPEN)).toEqual([50]);
  });

  // --- startMark / endMark ---

  it("endMark records a positive duration when startMark precedes it", async () => {
    PerfMetrics.startMark(METRIC_NAMES.ARTIFACT_PANE_OPEN);
    // Simulate some work — use a microtask delay so performance.now() advances
    await new Promise((r) => setTimeout(r, 1));
    const duration = PerfMetrics.endMark(METRIC_NAMES.ARTIFACT_PANE_OPEN);
    expect(duration).not.toBeNull();
    expect(duration!).toBeGreaterThanOrEqual(0);
    expect(PerfMetrics.getSamples(METRIC_NAMES.ARTIFACT_PANE_OPEN)).toHaveLength(1);
  });

  it("endMark returns null when startMark was never called", () => {
    const result = PerfMetrics.endMark(METRIC_NAMES.MEMORY_SEARCH);
    expect(result).toBeNull();
    expect(PerfMetrics.getSamples(METRIC_NAMES.MEMORY_SEARCH)).toHaveLength(0);
  });

  it("endMark clears the in-progress mark (second endMark is a no-op)", async () => {
    PerfMetrics.startMark(METRIC_NAMES.SESSION_HISTORY_LOAD);
    await new Promise((r) => setTimeout(r, 1));
    PerfMetrics.endMark(METRIC_NAMES.SESSION_HISTORY_LOAD);
    const second = PerfMetrics.endMark(METRIC_NAMES.SESSION_HISTORY_LOAD);
    expect(second).toBeNull();
    // Only one sample recorded
    expect(PerfMetrics.getSamples(METRIC_NAMES.SESSION_HISTORY_LOAD)).toHaveLength(1);
  });

  it("overwrites an in-progress startMark when called again", async () => {
    PerfMetrics.startMark(METRIC_NAMES.ARTIFACT_RENDER);
    await new Promise((r) => setTimeout(r, 1));
    // Second startMark resets the clock
    PerfMetrics.startMark(METRIC_NAMES.ARTIFACT_RENDER);
    await new Promise((r) => setTimeout(r, 1));
    PerfMetrics.endMark(METRIC_NAMES.ARTIFACT_RENDER);
    // Duration measured from the SECOND startMark, so samples length is 1
    expect(PerfMetrics.getSamples(METRIC_NAMES.ARTIFACT_RENDER)).toHaveLength(1);
  });

  // --- Ring-buffer cap ---

  it("caps samples at 1000 entries (ring buffer evicts oldest)", () => {
    for (let i = 0; i < 1100; i++) {
      PerfMetrics.record(METRIC_NAMES.TTFT, i);
    }
    const samples = PerfMetrics.getSamples(METRIC_NAMES.TTFT);
    expect(samples.length).toBe(1000);
    // Oldest (0..99) should have been evicted; newest should end with 1099
    expect(samples[samples.length - 1]).toBe(1099);
    expect(samples[0]).toBe(100); // First evicted 0..99, so [0] = 100
  });

  // --- getReport() ---

  it("returns null stats for metrics with no samples", () => {
    const report = PerfMetrics.getReport();
    for (const name of Object.values(METRIC_NAMES)) {
      expect(report[name]).toBeNull();
    }
  });

  it("returns correct p50/p95 in the report for a single metric", () => {
    // Record [10, 20, 30, 40, 50] for TTFT
    for (const v of [10, 20, 30, 40, 50]) {
      PerfMetrics.record(METRIC_NAMES.TTFT, v);
    }
    const report = PerfMetrics.getReport();
    const stats = report[METRIC_NAMES.TTFT];
    expect(stats).not.toBeNull();
    expect(stats!.count).toBe(5);
    // p50: sorted[0..4]=[10,20,30,40,50], idx=ceil(2.5)-1=2 → 30
    expect(stats!.p50).toBe(30);
    // p95: idx=ceil(4.75)-1=4 → 50
    expect(stats!.p95).toBe(50);
    expect(stats!.min).toBe(10);
    expect(stats!.max).toBe(50);
  });

  it("report shape covers all metric names", () => {
    PerfMetrics.record(METRIC_NAMES.TTFT, 100);
    const report = PerfMetrics.getReport();
    const reportKeys = Object.keys(report).sort();
    const expectedKeys = Object.values(METRIC_NAMES).sort();
    expect(reportKeys).toEqual(expectedKeys);
  });

  // --- reset() ---

  it("reset() clears all samples", () => {
    PerfMetrics.record(METRIC_NAMES.TTFT, 500);
    PerfMetrics.record(METRIC_NAMES.MEMORY_SEARCH, 100);
    PerfMetrics.reset();
    expect(PerfMetrics.getSamples(METRIC_NAMES.TTFT)).toHaveLength(0);
    expect(PerfMetrics.getSamples(METRIC_NAMES.MEMORY_SEARCH)).toHaveLength(0);
    const report = PerfMetrics.getReport();
    expect(report[METRIC_NAMES.TTFT]).toBeNull();
  });

  it("reset() cancels in-progress marks", async () => {
    PerfMetrics.startMark(METRIC_NAMES.SESSION_HISTORY_LOAD);
    PerfMetrics.reset();
    // endMark after reset should be no-op (mark was cleared)
    const result = PerfMetrics.endMark(METRIC_NAMES.SESSION_HISTORY_LOAD);
    expect(result).toBeNull();
  });
});
