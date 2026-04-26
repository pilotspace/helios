/**
 * Performance report evaluation against PRD §9.1 SLO thresholds.
 *
 * Compares measured MetricStats (from PerfMetrics.getReport()) against
 * the documented targets and kill-switch thresholds, then emits a
 * structured JSON result and optional console table output.
 *
 * FPS (streaming throughput) and static metrics (binary size, cold start)
 * are handled via dedicated report entry types injected at call time since
 * they cannot be captured as simple duration samples.
 */
import { METRIC_NAMES, type MetricName, type PerfReport } from "./perf-metrics";

// ---------------------------------------------------------------------------
// Threshold table — single source of truth matching PRD §9.1
// ---------------------------------------------------------------------------

/** SLO evaluation result for a single metric. */
export type SloStatus = "pass" | "warn" | "fail";

/** Threshold definition for a duration-based metric. */
export interface DurationThreshold {
  kind: "duration";
  /** Percentile to evaluate against (50 or 95). */
  percentile: 50 | 95;
  /** SLO target in milliseconds. Values at or below → "pass". */
  targetMs: number;
  /** Kill-switch threshold in milliseconds. Values above → "fail". */
  killSwitchMs: number;
  /** Human-readable label for console output. */
  label: string;
  /** Unit string for display. */
  unit: "ms";
}

/** Threshold definition for a rate metric (e.g. FPS). */
export interface RateThreshold {
  kind: "rate";
  /** Minimum acceptable sustained rate. Values at or above → "pass". */
  targetMin: number;
  /** Kill-switch floor. Values below → "fail". */
  killSwitchMin: number;
  /** Human-readable label for console output. */
  label: string;
  /** Unit string for display. */
  unit: "fps";
}

/** Threshold definition for a static measurement (e.g. binary size in MB). */
export interface StaticThreshold {
  kind: "static";
  /** Maximum acceptable value. Values at or below → "pass". */
  targetMax: number;
  /** Kill-switch ceiling. Values above → "fail". */
  killSwitchMax: number;
  /** Human-readable label for console output. */
  label: string;
  /** Unit string for display. */
  unit: "MB" | "s";
}

export type Threshold = DurationThreshold | RateThreshold | StaticThreshold;

/** Duration metric thresholds keyed by MetricName. */
export const DURATION_THRESHOLDS: Record<MetricName, DurationThreshold> = {
  [METRIC_NAMES.TTFT]: {
    kind: "duration",
    percentile: 50,
    targetMs: 800,
    killSwitchMs: 2500,
    label: "Time to first token (p50)",
    unit: "ms",
  },
  [METRIC_NAMES.ARTIFACT_PANE_OPEN]: {
    kind: "duration",
    percentile: 50,
    targetMs: 150,
    killSwitchMs: 500,
    label: "Artifact pane open (p50)",
    unit: "ms",
  },
  [METRIC_NAMES.SESSION_HISTORY_LOAD]: {
    kind: "duration",
    percentile: 50,
    targetMs: 300,
    killSwitchMs: 1000,
    label: "Session history load, 100 sessions (p50)",
    unit: "ms",
  },
  [METRIC_NAMES.ARTIFACT_RENDER]: {
    kind: "duration",
    percentile: 50,
    targetMs: 400,
    killSwitchMs: 1500,
    label: "Artifact rendering — React (p50)",
    unit: "ms",
  },
  [METRIC_NAMES.MEMORY_SEARCH]: {
    kind: "duration",
    percentile: 50,
    targetMs: 200,
    killSwitchMs: 1000,
    label: "Memory search, 1000 episodes (p50)",
    unit: "ms",
  },
};

/** P95 thresholds for metrics that have a separate p95 row in the PRD. */
export const TTFT_P95_THRESHOLD: DurationThreshold = {
  kind: "duration",
  percentile: 95,
  targetMs: 2000,
  killSwitchMs: 5000,
  label: "Time to first token (p95)",
  unit: "ms",
};

/** Rate threshold for streaming FPS. */
export const STREAMING_FPS_THRESHOLD: RateThreshold = {
  kind: "rate",
  targetMin: 40,
  killSwitchMin: 20,
  label: "Streaming FPS (sustained)",
  unit: "fps",
};

/** Static threshold for desktop binary size. */
export const BINARY_SIZE_THRESHOLD: StaticThreshold = {
  kind: "static",
  targetMax: 100,
  killSwitchMax: 150,
  label: "Desktop binary size",
  unit: "MB",
};

/** Static threshold for desktop cold start p50. */
export const COLD_START_THRESHOLD: StaticThreshold = {
  kind: "static",
  targetMax: 1.5,
  killSwitchMax: 4,
  label: "Desktop cold start (p50)",
  unit: "s",
};

// ---------------------------------------------------------------------------
// Evaluation logic
// ---------------------------------------------------------------------------

/** Result for a single SLO evaluation. */
export interface SloResult {
  /** Human-readable metric label. */
  label: string;
  /** Measured value (null = not measured). */
  measured: number | null;
  /** Display unit. */
  unit: string;
  /** Target value (pass threshold). */
  target: number;
  /** Kill-switch value. */
  killSwitch: number;
  /** Pass / warn (between target and kill-switch) / fail (above kill-switch). */
  status: SloStatus;
}

/**
 * Evaluate a duration metric sample against its threshold.
 *
 * @param measured - The p50 or p95 measurement in ms (null = not measured).
 * @param threshold - The threshold definition for this metric.
 * @returns SloResult with pass/warn/fail status.
 */
export function evaluateDuration(
  measured: number | null,
  threshold: DurationThreshold,
): SloResult {
  let status: SloStatus = "warn"; // Default when not yet measured

  if (measured !== null) {
    if (measured <= threshold.targetMs) {
      status = "pass";
    } else if (measured > threshold.killSwitchMs) {
      status = "fail";
    } else {
      status = "warn";
    }
  }

  return {
    label: threshold.label,
    measured,
    unit: threshold.unit,
    target: threshold.targetMs,
    killSwitch: threshold.killSwitchMs,
    status,
  };
}

/**
 * Evaluate a rate metric (FPS) against its threshold.
 * Note: for rates, higher is better so direction is inverted vs durations.
 *
 * @param measured - The measured rate (fps). Null = not measured.
 * @param threshold - The rate threshold definition.
 * @returns SloResult with pass/warn/fail status.
 */
export function evaluateRate(
  measured: number | null,
  threshold: RateThreshold,
): SloResult {
  let status: SloStatus = "warn";

  if (measured !== null) {
    if (measured >= threshold.targetMin) {
      status = "pass";
    } else if (measured < threshold.killSwitchMin) {
      status = "fail";
    } else {
      status = "warn";
    }
  }

  return {
    label: threshold.label,
    measured,
    unit: threshold.unit,
    target: threshold.targetMin,
    killSwitch: threshold.killSwitchMin,
    status,
  };
}

/**
 * Evaluate a static metric (binary size, cold start) against its threshold.
 *
 * @param measured - The measured value. Null = not measured.
 * @param threshold - The static threshold definition.
 * @returns SloResult with pass/warn/fail status.
 */
export function evaluateStatic(
  measured: number | null,
  threshold: StaticThreshold,
): SloResult {
  let status: SloStatus = "warn";

  if (measured !== null) {
    if (measured <= threshold.targetMax) {
      status = "pass";
    } else if (measured > threshold.killSwitchMax) {
      status = "fail";
    } else {
      status = "warn";
    }
  }

  return {
    label: threshold.label,
    measured,
    unit: threshold.unit,
    target: threshold.targetMax,
    killSwitch: threshold.killSwitchMax,
    status,
  };
}

// ---------------------------------------------------------------------------
// Full report generation
// ---------------------------------------------------------------------------

/** Inputs for metrics that cannot be captured as duration samples. */
export interface ExternalMetrics {
  /** Sustained streaming FPS. Null if not measured. */
  streamingFps?: number | null;
  /** Desktop binary size in MB. Null if not measured. */
  binarySizeMb?: number | null;
  /** Desktop cold-start p50 in seconds. Null if not measured. */
  coldStartS?: number | null;
}

/** Structured evaluation of all PRD §9.1 SLOs. */
export interface FullSloReport {
  /** ISO 8601 timestamp when the report was generated. */
  timestamp: string;
  /** Per-SLO evaluation results. */
  results: SloResult[];
  /** Summary counts. */
  summary: {
    pass: number;
    warn: number;
    fail: number;
    total: number;
  };
}

/**
 * Build a full SLO evaluation report from measured PerfMetrics data
 * and any externally supplied metric values.
 *
 * @param perfReport    - Output of PerfMetrics.getReport().
 * @param external      - FPS, binary size, cold-start values from external sources.
 * @returns FullSloReport with all metrics evaluated.
 */
export function buildSloReport(
  perfReport: PerfReport,
  external: ExternalMetrics = {},
): FullSloReport {
  const results: SloResult[] = [];

  // --- Duration metrics (p50) ---
  for (const [name, threshold] of Object.entries(DURATION_THRESHOLDS) as [
    MetricName,
    DurationThreshold,
  ][]) {
    const stats = perfReport[name];
    const measured = stats ? stats.p50 : null;
    results.push(evaluateDuration(measured, threshold));
  }

  // --- TTFT p95 (separate PRD row) ---
  const ttftStats = perfReport[METRIC_NAMES.TTFT];
  results.push(evaluateDuration(ttftStats ? ttftStats.p95 : null, TTFT_P95_THRESHOLD));

  // --- Rate metrics ---
  results.push(evaluateRate(external.streamingFps ?? null, STREAMING_FPS_THRESHOLD));

  // --- Static metrics ---
  results.push(evaluateStatic(external.binarySizeMb ?? null, BINARY_SIZE_THRESHOLD));
  results.push(evaluateStatic(external.coldStartS ?? null, COLD_START_THRESHOLD));

  const summary = {
    pass: results.filter((r) => r.status === "pass").length,
    warn: results.filter((r) => r.status === "warn").length,
    fail: results.filter((r) => r.status === "fail").length,
    total: results.length,
  };

  return {
    timestamp: new Date().toISOString(),
    results,
    summary,
  };
}

// ---------------------------------------------------------------------------
// Console table formatter
// ---------------------------------------------------------------------------

/** Status symbols for console output. */
const STATUS_SYMBOL: Record<SloStatus, string> = {
  pass: "PASS",
  warn: "WARN",
  fail: "FAIL",
};

/**
 * Print a formatted table of SLO results to the console.
 * Uses console.table when available, falls back to console.log rows.
 *
 * @param report - FullSloReport from buildSloReport().
 */
export function printSloReport(report: FullSloReport): void {
  console.log(`\nHelios Studio — PRD §9.1 SLO Report (${report.timestamp})`);
  console.log("=".repeat(80));

  const rows = report.results.map((r) => ({
    Status: STATUS_SYMBOL[r.status],
    Metric: r.label,
    Measured: r.measured !== null ? `${r.measured.toFixed(1)} ${r.unit}` : "—",
    Target: `≤ ${r.target} ${r.unit}`,
    "Kill Switch": `> ${r.killSwitch} ${r.unit}`,
  }));

  console.table(rows);

  const { pass, warn, fail, total } = report.summary;
  console.log(`\nSummary: ${pass} pass / ${warn} warn / ${fail} fail (${total} total)`);

  if (fail > 0) {
    console.error(`\nFAIL: ${fail} metric(s) exceeded kill-switch threshold.`);
  } else if (warn > 0) {
    console.warn(`\nWARN: ${warn} metric(s) between target and kill-switch.`);
  } else {
    console.log("\nAll metrics within SLO targets.");
  }
}
