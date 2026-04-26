/**
 * CostTicker — live cost/time/steps counter in the header bar.
 *
 * AGT-12: Displays running cost, elapsed time, and step count in the format:
 *   "Xm Ys · $Z.ZZ · N steps"
 * Middle dot (U+00B7) separator, Geist Mono 11px, weight 400.
 *
 * Visible when agent is running OR accumulated cost > 0 in the session.
 *
 * Threshold colors from UI-SPEC §6:
 *   0–59%:  --fg-secondary (idle)
 *   60–79%: #E0B050 (warning amber)
 *   80–94%: #E0B050 pulsing
 *   95–100%: #D96565 (error red) pulsing
 *
 * Accessibility: aria-live="polite" region updated every 10s (not every tick
 * — avoids screen reader spam per AGT-12 spec).
 */
import { useState, useEffect } from "react";
import { useAgentStore } from "../../stores/agent-store";

/** Middle dot separator with single space on each side (U+00B7). */
const DOT = " · ";

/**
 * Determine the CSS color class based on context window percentage.
 * Returns inline style color string for threshold states.
 */
function getThresholdColor(pct: number): string {
  if (pct >= 95) return "#D96565"; // error red
  if (pct >= 60) return "#E0B050"; // warning amber
  return "var(--color-fg-secondary)";
}

/**
 * Whether the pulsing animation should apply (80–100%).
 */
function shouldPulse(pct: number): boolean {
  return pct >= 80;
}

/**
 * Format elapsed seconds into "Xm Ys" display string.
 * e.g. 125s → "2m 5s", 45s → "0m 45s"
 */
function formatElapsed(totalSeconds: number): string {
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}m ${seconds}s`;
}

/**
 * CostTicker component displaying running cost, elapsed time and step count.
 */
export function CostTicker() {
  const agentRunning = useAgentStore((s) => s.agentRunning);
  const cost = useAgentStore((s) => s.cost);
  const isCapReached = useAgentStore((s) => s.isCapReached());

  // ARIA live region: update the accessible label every 10 seconds, not every tick.
  const [ariaLabel, setAriaLabel] = useState("");

  useEffect(() => {
    function buildAriaLabel() {
      const mins = Math.floor(cost.elapsedSeconds / 60);
      const secs = cost.elapsedSeconds % 60;
      return `Agent cost: ${mins} minutes ${secs} seconds, $${cost.costUsd.toFixed(2)}, ${cost.steps} steps`;
    }

    // Update immediately on mount/first render.
    setAriaLabel(buildAriaLabel());

    // Then update every 10 seconds per accessibility spec (not every tick).
    const interval = setInterval(() => {
      setAriaLabel(buildAriaLabel());
    }, 10_000);

    return () => clearInterval(interval);
  }, [cost.elapsedSeconds, cost.costUsd, cost.steps]);

  // Visible when running OR accumulated cost > 0.
  const visible = agentRunning || cost.costUsd > 0;
  if (!visible) return null;

  const pct = cost.contextWindowPercent;
  const color = getThresholdColor(pct);
  const pulse = shouldPulse(pct);

  return (
    <span
      aria-live="polite"
      aria-label={ariaLabel}
      className={[
        // Geist Mono, 11px, weight 400 (UI-SPEC §6)
        "font-mono text-[11px] font-normal",
        "whitespace-nowrap",
        // Pulsing animation at 80%+ (reduced-motion safe — only pulse class)
        pulse ? "animate-pulse" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      style={{ color }}
    >
      {formatElapsed(cost.elapsedSeconds)}
      {DOT}
      {`$${cost.costUsd.toFixed(2)}`}
      {DOT}
      {`${cost.steps} steps`}
      {isCapReached && (
        <span style={{ color: "#D96565" }}>
          {DOT}
          Cap reached
        </span>
      )}
    </span>
  );
}
