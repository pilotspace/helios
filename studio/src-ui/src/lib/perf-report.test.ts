/**
 * Unit tests for lib/perf-report.ts
 *
 * Covers:
 * - evaluateDuration(): pass at target, warn between, fail above kill-switch,
 *   null measured.
 * - evaluateRate(): pass at min, warn between, fail below kill-switch floor.
 * - evaluateStatic(): pass at max, warn between, fail above kill-switch.
 * - buildSloReport(): correct result count, summary arithmetic, timestamp.
 * - printSloReport(): smoke test (does not throw).
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import {
  evaluateDuration,
  evaluateRate,
  evaluateStatic,
  buildSloReport,
  printSloReport,
  DURATION_THRESHOLDS,
  TTFT_P95_THRESHOLD,
  STREAMING_FPS_THRESHOLD,
  BINARY_SIZE_THRESHOLD,
  COLD_START_THRESHOLD,
  type DurationThreshold,
  type RateThreshold,
  type StaticThreshold,
} from "./perf-report";
import { METRIC_NAMES, type PerfReport } from "./perf-metrics";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function emptyPerfReport(): PerfReport {
  return {
    [METRIC_NAMES.TTFT]: null,
    [METRIC_NAMES.ARTIFACT_PANE_OPEN]: null,
    [METRIC_NAMES.SESSION_HISTORY_LOAD]: null,
    [METRIC_NAMES.ARTIFACT_RENDER]: null,
    [METRIC_NAMES.MEMORY_SEARCH]: null,
  };
}

function perfReportWith(name: typeof METRIC_NAMES[keyof typeof METRIC_NAMES], p50: number, p95 = p50 * 1.5): PerfReport {
  return {
    ...emptyPerfReport(),
    [name]: { count: 10, p50, p95, min: p50 * 0.5, max: p95 * 1.1 },
  };
}

// A minimal duration threshold fixture to avoid coupling tests to PRD values
const SAMPLE_DURATION_THRESHOLD: DurationThreshold = {
  kind: "duration",
  percentile: 50,
  targetMs: 100,
  killSwitchMs: 300,
  label: "Sample duration metric",
  unit: "ms",
};

const SAMPLE_RATE_THRESHOLD: RateThreshold = {
  kind: "rate",
  targetMin: 40,
  killSwitchMin: 20,
  label: "Sample rate metric",
  unit: "fps",
};

const SAMPLE_STATIC_THRESHOLD: StaticThreshold = {
  kind: "static",
  targetMax: 100,
  killSwitchMax: 150,
  label: "Sample static metric",
  unit: "MB",
};

// ---------------------------------------------------------------------------
// evaluateDuration()
// ---------------------------------------------------------------------------

describe("evaluateDuration()", () => {
  it("returns 'pass' when measured equals target", () => {
    const result = evaluateDuration(100, SAMPLE_DURATION_THRESHOLD);
    expect(result.status).toBe("pass");
    expect(result.measured).toBe(100);
  });

  it("returns 'pass' when measured is below target", () => {
    const result = evaluateDuration(50, SAMPLE_DURATION_THRESHOLD);
    expect(result.status).toBe("pass");
  });

  it("returns 'warn' when measured is between target and kill-switch", () => {
    const result = evaluateDuration(200, SAMPLE_DURATION_THRESHOLD);
    expect(result.status).toBe("warn");
  });

  it("returns 'warn' when measured equals kill-switch exactly", () => {
    // Kill-switch is EXCLUSIVE (> killSwitch = fail, = killSwitch = warn)
    const result = evaluateDuration(300, SAMPLE_DURATION_THRESHOLD);
    expect(result.status).toBe("warn");
  });

  it("returns 'fail' when measured exceeds kill-switch", () => {
    const result = evaluateDuration(301, SAMPLE_DURATION_THRESHOLD);
    expect(result.status).toBe("fail");
  });

  it("returns 'warn' when measured is null (not yet measured)", () => {
    const result = evaluateDuration(null, SAMPLE_DURATION_THRESHOLD);
    expect(result.status).toBe("warn");
    expect(result.measured).toBeNull();
  });

  it("populates label, target, killSwitch, and unit from threshold", () => {
    const result = evaluateDuration(50, SAMPLE_DURATION_THRESHOLD);
    expect(result.label).toBe("Sample duration metric");
    expect(result.target).toBe(100);
    expect(result.killSwitch).toBe(300);
    expect(result.unit).toBe("ms");
  });
});

// ---------------------------------------------------------------------------
// evaluateRate()
// ---------------------------------------------------------------------------

describe("evaluateRate()", () => {
  it("returns 'pass' when measured equals targetMin", () => {
    const result = evaluateRate(40, SAMPLE_RATE_THRESHOLD);
    expect(result.status).toBe("pass");
  });

  it("returns 'pass' when measured exceeds targetMin", () => {
    const result = evaluateRate(60, SAMPLE_RATE_THRESHOLD);
    expect(result.status).toBe("pass");
  });

  it("returns 'warn' when measured is between kill-switch and target", () => {
    const result = evaluateRate(30, SAMPLE_RATE_THRESHOLD);
    expect(result.status).toBe("warn");
  });

  it("returns 'warn' when measured equals killSwitchMin exactly", () => {
    const result = evaluateRate(20, SAMPLE_RATE_THRESHOLD);
    expect(result.status).toBe("warn");
  });

  it("returns 'fail' when measured is below killSwitchMin", () => {
    const result = evaluateRate(19, SAMPLE_RATE_THRESHOLD);
    expect(result.status).toBe("fail");
  });

  it("returns 'warn' when measured is null", () => {
    const result = evaluateRate(null, SAMPLE_RATE_THRESHOLD);
    expect(result.status).toBe("warn");
    expect(result.measured).toBeNull();
  });

  it("populates label, target, killSwitch, and unit from threshold", () => {
    const result = evaluateRate(40, SAMPLE_RATE_THRESHOLD);
    expect(result.label).toBe("Sample rate metric");
    expect(result.target).toBe(40);
    expect(result.killSwitch).toBe(20);
    expect(result.unit).toBe("fps");
  });
});

// ---------------------------------------------------------------------------
// evaluateStatic()
// ---------------------------------------------------------------------------

describe("evaluateStatic()", () => {
  it("returns 'pass' when measured equals targetMax", () => {
    const result = evaluateStatic(100, SAMPLE_STATIC_THRESHOLD);
    expect(result.status).toBe("pass");
  });

  it("returns 'pass' when measured is below targetMax", () => {
    const result = evaluateStatic(80, SAMPLE_STATIC_THRESHOLD);
    expect(result.status).toBe("pass");
  });

  it("returns 'warn' when measured is between target and kill-switch", () => {
    const result = evaluateStatic(120, SAMPLE_STATIC_THRESHOLD);
    expect(result.status).toBe("warn");
  });

  it("returns 'warn' when measured equals killSwitchMax exactly", () => {
    const result = evaluateStatic(150, SAMPLE_STATIC_THRESHOLD);
    expect(result.status).toBe("warn");
  });

  it("returns 'fail' when measured exceeds killSwitchMax", () => {
    const result = evaluateStatic(151, SAMPLE_STATIC_THRESHOLD);
    expect(result.status).toBe("fail");
  });

  it("returns 'warn' when measured is null", () => {
    const result = evaluateStatic(null, SAMPLE_STATIC_THRESHOLD);
    expect(result.status).toBe("warn");
    expect(result.measured).toBeNull();
  });
});

// ---------------------------------------------------------------------------
// buildSloReport()
// ---------------------------------------------------------------------------

describe("buildSloReport()", () => {
  it("includes all 9 PRD metric rows in results", () => {
    const report = buildSloReport(emptyPerfReport());
    // 5 duration p50 + 1 TTFT p95 + 1 FPS + 1 binary size + 1 cold start = 9
    expect(report.results).toHaveLength(9);
  });

  it("summary counts are consistent with result statuses", () => {
    const report = buildSloReport(emptyPerfReport());
    const { pass, warn, fail, total } = report.summary;
    expect(pass + warn + fail).toBe(total);
    expect(total).toBe(report.results.length);
  });

  it("all results are 'warn' when no measurements are supplied", () => {
    const report = buildSloReport(emptyPerfReport());
    expect(report.summary.warn).toBe(9);
    expect(report.summary.pass).toBe(0);
    expect(report.summary.fail).toBe(0);
  });

  it("produces a 'pass' result for TTFT when within target", () => {
    // TTFT target p50 = 800ms
    const perf = perfReportWith(METRIC_NAMES.TTFT, 500, 1500);
    const report = buildSloReport(perf);
    const ttftP50 = report.results.find((r) => r.label === DURATION_THRESHOLDS[METRIC_NAMES.TTFT].label);
    expect(ttftP50?.status).toBe("pass");
  });

  it("produces a 'fail' result for TTFT when above kill-switch", () => {
    // TTFT kill-switch p50 = 2500ms
    const perf = perfReportWith(METRIC_NAMES.TTFT, 3000, 6000);
    const report = buildSloReport(perf);
    const ttftP50 = report.results.find((r) => r.label === DURATION_THRESHOLDS[METRIC_NAMES.TTFT].label);
    expect(ttftP50?.status).toBe("fail");
  });

  it("evaluates TTFT p95 separately using the p95 threshold", () => {
    // p95 target = 2000ms, kill-switch = 5000ms
    // Inject a perf report with p95 = 4000 (between target and kill-switch → warn)
    const perf = perfReportWith(METRIC_NAMES.TTFT, 500, 4000);
    const report = buildSloReport(perf);
    const ttftP95 = report.results.find((r) => r.label === TTFT_P95_THRESHOLD.label);
    expect(ttftP95?.status).toBe("warn");
  });

  it("evaluates streaming FPS from external input — pass", () => {
    const report = buildSloReport(emptyPerfReport(), { streamingFps: 45 });
    const fps = report.results.find((r) => r.label === STREAMING_FPS_THRESHOLD.label);
    expect(fps?.status).toBe("pass");
    expect(fps?.measured).toBe(45);
  });

  it("evaluates streaming FPS from external input — fail", () => {
    const report = buildSloReport(emptyPerfReport(), { streamingFps: 15 });
    const fps = report.results.find((r) => r.label === STREAMING_FPS_THRESHOLD.label);
    expect(fps?.status).toBe("fail");
  });

  it("evaluates binary size from external input — pass", () => {
    const report = buildSloReport(emptyPerfReport(), { binarySizeMb: 80 });
    const bs = report.results.find((r) => r.label === BINARY_SIZE_THRESHOLD.label);
    expect(bs?.status).toBe("pass");
  });

  it("evaluates binary size from external input — fail", () => {
    const report = buildSloReport(emptyPerfReport(), { binarySizeMb: 160 });
    const bs = report.results.find((r) => r.label === BINARY_SIZE_THRESHOLD.label);
    expect(bs?.status).toBe("fail");
  });

  it("evaluates cold start from external input — pass", () => {
    const report = buildSloReport(emptyPerfReport(), { coldStartS: 1.2 });
    const cs = report.results.find((r) => r.label === COLD_START_THRESHOLD.label);
    expect(cs?.status).toBe("pass");
  });

  it("evaluates cold start from external input — fail", () => {
    const report = buildSloReport(emptyPerfReport(), { coldStartS: 5 });
    const cs = report.results.find((r) => r.label === COLD_START_THRESHOLD.label);
    expect(cs?.status).toBe("fail");
  });

  it("timestamp is a valid ISO 8601 string", () => {
    const report = buildSloReport(emptyPerfReport());
    expect(() => new Date(report.timestamp)).not.toThrow();
    expect(new Date(report.timestamp).toISOString()).toBe(report.timestamp);
  });
});

// ---------------------------------------------------------------------------
// printSloReport() — smoke test (does not throw, calls console methods)
// ---------------------------------------------------------------------------

describe("printSloReport()", () => {
  beforeEach(() => {
    vi.spyOn(console, "log").mockImplementation(() => undefined);
    vi.spyOn(console, "table").mockImplementation(() => undefined);
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    vi.spyOn(console, "error").mockImplementation(() => undefined);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("does not throw with an all-warn report", () => {
    const report = buildSloReport(emptyPerfReport());
    expect(() => printSloReport(report)).not.toThrow();
  });

  it("calls console.log with the timestamp header", () => {
    const report = buildSloReport(emptyPerfReport());
    printSloReport(report);
    const logCalls = (console.log as ReturnType<typeof vi.spyOn>).mock.calls
      .flat()
      .join(" ");
    expect(logCalls).toContain("PRD §9.1 SLO Report");
  });

  it("calls console.table with the results rows", () => {
    const report = buildSloReport(emptyPerfReport());
    printSloReport(report);
    expect(console.table).toHaveBeenCalledTimes(1);
  });

  it("calls console.error when any metric fails", () => {
    const perf = perfReportWith(METRIC_NAMES.TTFT, 3000, 6000);
    const report = buildSloReport(perf);
    printSloReport(report);
    expect(console.error).toHaveBeenCalled();
  });

  it("calls console.warn when metrics are in warn state but none fail", () => {
    // All metrics unmeasured → all 'warn', no 'fail'
    const report = buildSloReport(emptyPerfReport());
    printSloReport(report);
    expect(console.warn).toHaveBeenCalled();
    expect(console.error).not.toHaveBeenCalled();
  });

  it("logs success message when all metrics pass", () => {
    // Inject passing values for all metrics
    const perf: PerfReport = {
      [METRIC_NAMES.TTFT]: { count: 5, p50: 400, p95: 1000, min: 200, max: 1200 },
      [METRIC_NAMES.ARTIFACT_PANE_OPEN]: { count: 5, p50: 80, p95: 120, min: 60, max: 140 },
      [METRIC_NAMES.SESSION_HISTORY_LOAD]: { count: 5, p50: 150, p95: 250, min: 100, max: 300 },
      [METRIC_NAMES.ARTIFACT_RENDER]: { count: 5, p50: 200, p95: 350, min: 100, max: 400 },
      [METRIC_NAMES.MEMORY_SEARCH]: { count: 5, p50: 100, p95: 180, min: 50, max: 200 },
    };
    const report = buildSloReport(perf, {
      streamingFps: 45,
      binarySizeMb: 80,
      coldStartS: 1.0,
    });
    printSloReport(report);
    const logCalls = (console.log as ReturnType<typeof vi.spyOn>).mock.calls
      .flat()
      .join(" ");
    expect(logCalls).toContain("All metrics within SLO targets");
    expect(console.error).not.toHaveBeenCalled();
    expect(console.warn).not.toHaveBeenCalled();
  });
});
