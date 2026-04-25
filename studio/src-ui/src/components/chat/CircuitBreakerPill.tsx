/**
 * CircuitBreakerPill -- inline text showing circuit breaker state with provider fallback.
 *
 * UI-SPEC Section 9 (MDL-10):
 * - Position: inline below failed response
 * - Format: "{Provider} paused . using {Fallback} for now . probing in {Xs}"
 * - Size: 11px micro / 400 / fg-tertiary
 * - Left icon: Lucide AlertTriangle 12px in --warning
 * - No background -- inline text with icon
 * - On probe success: updates to "{Provider} recovered . back to {Provider}" then fades out 1s
 * - On probe exhausted: "{Provider} unavailable . using {Fallback}", no countdown
 */

import { useState, useEffect, useRef } from "react";
import { AlertTriangle } from "lucide-react";

interface CircuitBreakerPillProps {
  /** Provider name whose circuit changed state. */
  provider: string;
  /** Fallback provider name (if falling back). Null if no fallback. */
  fallback: string | null;
  /** Current circuit state. */
  state: "open" | "recovered" | "exhausted";
  /** Milliseconds until probe attempt (when state is "open"). */
  probeInMs?: number;
}

export function CircuitBreakerPill({
  provider,
  fallback,
  state,
  probeInMs,
}: CircuitBreakerPillProps) {
  const [remainingMs, setRemainingMs] = useState(probeInMs ?? 0);
  const [fading, setFading] = useState(false);
  const intervalRef = useRef<ReturnType<typeof setInterval> | null>(null);

  // Start countdown when in "open" state with probeInMs
  useEffect(() => {
    if (state === "open" && probeInMs !== undefined && probeInMs > 0) {
      setRemainingMs(probeInMs);
      intervalRef.current = setInterval(() => {
        setRemainingMs((prev) => {
          const next = prev - 1000;
          if (next <= 0) {
            if (intervalRef.current !== null) {
              clearInterval(intervalRef.current);
              intervalRef.current = null;
            }
            return 0;
          }
          return next;
        });
      }, 1000);
    }

    return () => {
      if (intervalRef.current !== null) {
        clearInterval(intervalRef.current);
        intervalRef.current = null;
      }
    };
  }, [state, probeInMs]);

  // Fade out on recovery
  useEffect(() => {
    if (state === "recovered") {
      const timer = setTimeout(() => setFading(true), 0);
      return () => clearTimeout(timer);
    }
    setFading(false);
  }, [state]);

  const seconds = Math.max(0, Math.ceil(remainingMs / 1000));
  const dot = "·"; // middle dot

  let text: string;
  switch (state) {
    case "open":
      if (fallback !== null) {
        text = `${provider} paused ${dot} using ${fallback} for now ${dot} probing in ${seconds}s`;
      } else {
        text = `${provider} paused ${dot} probing in ${seconds}s`;
      }
      break;
    case "recovered":
      text = `${provider} recovered ${dot} back to ${provider}`;
      break;
    case "exhausted":
      if (fallback !== null) {
        text = `${provider} unavailable ${dot} using ${fallback}`;
      } else {
        text = `${provider} unavailable`;
      }
      break;
  }

  return (
    <div
      className={`flex items-center gap-[4px] mt-[6px] transition-opacity duration-1000 ${
        fading ? "opacity-0" : "opacity-100"
      }`}
      data-testid="circuit-breaker-pill"
      role="status"
      aria-live="polite"
    >
      <AlertTriangle
        size={12}
        style={{ color: "var(--color-warning, #E0B050)" }}
        aria-hidden="true"
      />
      <span className="text-[11px] font-normal text-[var(--color-fg-tertiary)] leading-[1.3]">
        {text}
      </span>
    </div>
  );
}
