/**
 * RateLimitBanner -- inline warning banner with live retry countdown.
 *
 * UI-SPEC Section 8 (MDL-09):
 * - Position: inline above the streaming response
 * - Height: 36px, full chat-column width
 * - Background: --warning (#E0B050) at 10% alpha
 * - Left icon: Lucide Clock 14px in --warning color
 * - Copy: "Rate limit . retrying in {Xs}" with live countdown
 * - Right: dismiss X button (Lucide X, 12px, fg-tertiary)
 * - Radius: 8px
 * - role="alert" aria-live="assertive" (time-sensitive)
 * - Auto-removes when retry succeeds (stream resumes)
 */

import { useState, useEffect, useCallback, useRef } from "react";
import { Clock, X } from "lucide-react";

interface RateLimitBannerProps {
  /** Initial milliseconds until retry. Countdown starts from this value. */
  retryAfterMs: number;
  /** Called when the user dismisses the banner. */
  onDismiss: () => void;
}

export function RateLimitBanner({ retryAfterMs, onDismiss }: RateLimitBannerProps) {
  const [remainingMs, setRemainingMs] = useState(retryAfterMs);
  const intervalRef = useRef<ReturnType<typeof setInterval> | null>(null);

  // Start countdown on mount or when retryAfterMs changes
  useEffect(() => {
    setRemainingMs(retryAfterMs);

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

    return () => {
      if (intervalRef.current !== null) {
        clearInterval(intervalRef.current);
        intervalRef.current = null;
      }
    };
  }, [retryAfterMs]);

  const handleDismiss = useCallback(() => {
    if (intervalRef.current !== null) {
      clearInterval(intervalRef.current);
      intervalRef.current = null;
    }
    onDismiss();
  }, [onDismiss]);

  const seconds = Math.max(0, Math.ceil(remainingMs / 1000));

  return (
    <div
      className="flex items-center gap-[8px] h-[36px] w-full rounded-[8px] px-[12px]"
      style={{ backgroundColor: "rgba(224, 176, 80, 0.10)" }}
      role="alert"
      aria-live="assertive"
      data-testid="rate-limit-banner"
    >
      <Clock
        size={14}
        style={{ color: "var(--color-warning, #E0B050)" }}
        aria-hidden="true"
      />
      <span className="flex-1 text-[13px] font-normal text-[var(--color-fg-primary)]">
        Rate limit
        <span className="mx-[4px]" aria-hidden="true">&middot;</span>
        retrying in {seconds}s
      </span>
      <button
        type="button"
        onClick={handleDismiss}
        className="flex items-center justify-center p-[4px] rounded-[4px] hover:bg-[var(--color-bg-raised)] transition-colors"
        aria-label="Dismiss rate limit banner"
      >
        <X
          size={12}
          className="text-[var(--color-fg-tertiary)]"
        />
      </button>
    </div>
  );
}
