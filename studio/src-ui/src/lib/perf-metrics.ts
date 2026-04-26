/**
 * Performance measurement harness for Helios Studio.
 *
 * Instruments the PRD §9.1 SLO metrics. Active in dev and test modes;
 * no-op in production builds. Covers duration-based metrics only —
 * FPS (streaming throughput) and static metrics (binary size, cold-start)
 * are handled separately in perf-report.ts.
 *
 * Usage:
 *   PerfMetrics.startMark(METRIC_NAMES.TTFT);
 *   // ... first token arrives ...
 *   PerfMetrics.endMark(METRIC_NAMES.TTFT);
 *
 * Or, if the duration is already known:
 *   PerfMetrics.record(METRIC_NAMES.SESSION_LOAD, durationMs);
 */

// ---------------------------------------------------------------------------
// Metric name constants
// ---------------------------------------------------------------------------

/** Canonical names for all duration-based SLO metrics. */
export const METRIC_NAMES = {
  /** Time from request sent to first token received (ms). */
  TTFT: "ttft",
  /** Time to open / reveal the artifact pane (ms). */
  ARTIFACT_PANE_OPEN: "artifact_pane_open",
  /** Time to hydrate the session list from the backend (ms). */
  SESSION_HISTORY_LOAD: "session_history_load",
  /** Time for the artifact React renderer to produce DOM (ms). */
  ARTIFACT_RENDER: "artifact_render",
  /** Time for a memory recall query to return results (ms). */
  MEMORY_SEARCH: "memory_search",
} as const;

/** Union type of valid metric name strings. */
export type MetricName = (typeof METRIC_NAMES)[keyof typeof METRIC_NAMES];

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/** Aggregated statistics for a single metric. */
export interface MetricStats {
  /** Number of samples recorded. */
  count: number;
  /** 50th percentile (median) in milliseconds. */
  p50: number;
  /** 95th percentile in milliseconds. */
  p95: number;
  /** Minimum sample value in milliseconds. */
  min: number;
  /** Maximum sample value in milliseconds. */
  max: number;
}

/**
 * Full performance report keyed by metric name.
 * Value is null when no samples have been recorded for that metric.
 */
export type PerfReport = Record<MetricName, MetricStats | null>;

// ---------------------------------------------------------------------------
// Percentile calculation (nearest-rank, 1-based)
// ---------------------------------------------------------------------------

/**
 * Compute a percentile from an unsorted array of samples using nearest-rank.
 *
 * Algorithm: sort ascending, index = ceil(p/100 * n) - 1, clamped to [0, n-1].
 * For n=0 returns null. For n=1 returns that single value for any p.
 *
 * @param samples - Raw duration samples (may be unsorted, may contain duplicates).
 * @param p       - Percentile in [0, 100].
 * @returns The percentile value, or null if samples is empty.
 */
export function percentile(samples: readonly number[], p: number): number | null {
  if (samples.length === 0) return null;
  const sorted = [...samples].sort((a, b) => a - b);
  const n = sorted.length;
  // Nearest-rank: ceil(p/100 * n) gives 1-based rank; convert to 0-based index.
  const idx = Math.max(0, Math.min(n - 1, Math.ceil((p / 100) * n) - 1));
  return sorted[idx] ?? null;
}

// ---------------------------------------------------------------------------
// Ring buffer cap — prevents unbounded memory growth in long-lived sessions.
// ---------------------------------------------------------------------------

const MAX_SAMPLES = 1000;

// ---------------------------------------------------------------------------
// PerfMetrics singleton
// ---------------------------------------------------------------------------

/**
 * Singleton performance metrics collector.
 *
 * Active only when `import.meta.env.MODE !== 'production'` so that
 * production builds compile out as no-ops without dead code.
 *
 * All methods are safe to call unconditionally; they are no-ops in
 * production and accumulate measurements in dev/test.
 */
class PerfMetricsClass {
  /** Stored duration samples per metric name (ring-capped at MAX_SAMPLES). */
  private readonly _samples: Map<string, number[]> = new Map();

  /** In-progress mark timestamps keyed by mark name. */
  private readonly _marks: Map<string, number> = new Map();

  /**
   * True when we are NOT in a production build.
   * Vitest runs with MODE='test', Vite dev runs with MODE='development',
   * so both get measurements. Only `vite build` sets MODE='production'.
   */
  private readonly _active: boolean =
    typeof import.meta !== "undefined" &&
    import.meta.env?.MODE !== "production";

  // --- Public API ---

  /**
   * Start a timing mark. Pair with `endMark(name)` to record a duration.
   * If a mark with this name is already in progress it is overwritten.
   *
   * @param name - Metric name constant from METRIC_NAMES.
   */
  startMark(name: string): void {
    if (!this._active) return;
    this._marks.set(name, performance.now());
  }

  /**
   * End a timing mark and record the elapsed duration.
   * No-op if `startMark(name)` was never called.
   *
   * @param name - Metric name constant from METRIC_NAMES.
   * @returns Duration in milliseconds, or null if no matching start mark.
   */
  endMark(name: string): number | null {
    if (!this._active) return null;
    const start = this._marks.get(name);
    if (start === undefined) return null;
    const duration = performance.now() - start;
    this._marks.delete(name);
    this._storeSample(name, duration);
    return duration;
  }

  /**
   * Directly record a pre-computed duration (when start/end timestamps are
   * already available from the event payload or IPC layer).
   *
   * @param name       - Metric name constant from METRIC_NAMES.
   * @param durationMs - Duration in milliseconds (must be ≥ 0).
   */
  record(name: string, durationMs: number): void {
    if (!this._active) return;
    if (durationMs < 0) return; // Guard against clock skew
    this._storeSample(name, durationMs);
  }

  /**
   * Compute p50/p95 statistics for each known metric and return a report.
   * Metrics with no samples are represented as null.
   *
   * @returns A structured report object keyed by MetricName.
   */
  getReport(): PerfReport {
    const names = Object.values(METRIC_NAMES) as MetricName[];
    const report = {} as PerfReport;

    for (const name of names) {
      const samples = this._samples.get(name);
      if (!samples || samples.length === 0) {
        report[name] = null;
        continue;
      }
      const p50 = percentile(samples, 50)!;
      const p95 = percentile(samples, 95)!;
      const min = Math.min(...samples);
      const max = Math.max(...samples);
      report[name] = { count: samples.length, p50, p95, min, max };
    }

    return report;
  }

  /**
   * Return the raw sample array for a metric (primarily for testing).
   * Returns an empty array if no samples have been recorded.
   *
   * @param name - Metric name constant.
   */
  getSamples(name: string): readonly number[] {
    return this._samples.get(name) ?? [];
  }

  /**
   * Reset all measurements. Useful between test runs or benchmark sessions.
   */
  reset(): void {
    this._samples.clear();
    this._marks.clear();
  }

  // --- Internal helpers ---

  private _storeSample(name: string, durationMs: number): void {
    let arr = this._samples.get(name);
    if (!arr) {
      arr = [];
      this._samples.set(name, arr);
    }
    // Ring cap: evict oldest when limit reached
    if (arr.length >= MAX_SAMPLES) {
      arr.shift();
    }
    arr.push(durationMs);
  }
}

/**
 * Singleton instance. Import and use directly:
 * ```ts
 * import { PerfMetrics, METRIC_NAMES } from '@/lib/perf-metrics';
 * PerfMetrics.startMark(METRIC_NAMES.TTFT);
 * ```
 */
export const PerfMetrics = new PerfMetricsClass();
