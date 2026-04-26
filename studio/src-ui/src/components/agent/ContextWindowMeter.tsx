/**
 * ContextWindowMeter — thin 4px horizontal bar displayed above the chat content area.
 *
 * AGT-12 (context window meter spec from UI-SPEC §6):
 * - Hidden at 0–59% context window usage.
 * - Amber fill at 60%+.
 * - Amber fill pulsing at 80%+.
 * - Red fill pulsing at 95%+.
 * - Full width of parent, fills proportionally from left.
 *
 * Accessibility: aria-label "Context window: X% full" per spec.
 *
 * Reduced-motion (SET-08): when prefers-reduced-motion is active,
 * pulse animations are suppressed via Tailwind's motion-safe modifier.
 */
import { useAgentStore } from "../../stores/agent-store";

/**
 * Determine fill color based on context window percentage threshold.
 */
function getMeterColor(pct: number): string {
  if (pct >= 95) return "#D96565"; // error red
  if (pct >= 60) return "#E0B050"; // warning amber
  return "transparent";
}

/**
 * ContextWindowMeter — renders a 4px bar spanning full width above content area.
 * Hidden when contextWindowPercent < 60.
 */
export function ContextWindowMeter() {
  const contextWindowPercent = useAgentStore(
    (s) => s.cost.contextWindowPercent,
  );

  // Hidden below 60%
  if (contextWindowPercent < 60) return null;

  const pct = Math.min(contextWindowPercent, 100);
  const color = getMeterColor(pct);
  const pulse = pct >= 80;

  return (
    <div
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={pct}
      aria-label={`Context window: ${pct}% full`}
      className="w-full h-[4px] relative overflow-hidden bg-transparent shrink-0"
    >
      <div
        className={[
          "h-full transition-[width,background-color] duration-300",
          // Pulsing animation at 80%+ — suppressed when reduced-motion active
          pulse ? "motion-safe:animate-pulse" : "",
        ]
          .filter(Boolean)
          .join(" ")}
        style={{
          width: `${pct}%`,
          backgroundColor: color,
        }}
      />
    </div>
  );
}
