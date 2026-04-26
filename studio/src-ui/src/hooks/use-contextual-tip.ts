/**
 * useContextualTip — contextual tooltip state machine.
 *
 * Enforces three constraints before allowing a new tip to appear:
 * 1. Tip must not already be dismissed (localStorage gate).
 * 2. Max 2 tips visible simultaneously (concurrent cap).
 * 3. Max 1 new tip per 30-second window (throttle).
 *
 * Usage:
 * ```tsx
 * const { canShowTip, showTip, hideTip, onDismiss, activeTips, isTipDismissed } =
 *   useContextualTip();
 *
 * if (canShowTip("tip-slash-menu")) showTip("tip-slash-menu");
 * // ...
 * {activeTips.has("tip-slash-menu") && (
 *   <ContextualTip id="tip-slash-menu" body="..." onDismiss={() => onDismiss("tip-slash-menu")} />
 * )}
 * ```
 */
import { useState, useCallback, useRef } from "react";
import {
  isTipDismissed as readTipDismissed,
  dismissTip,
  type TipId,
} from "@/lib/onboarding";

/** Maximum number of tips visible at the same time. */
const MAX_CONCURRENT = 2;

/** Minimum milliseconds between showing any two new tips. */
const THROTTLE_MS = 30_000;

/**
 * Manages contextual tooltip visibility with throttle, concurrent cap, and
 * localStorage-backed permanent dismiss.
 */
export function useContextualTip() {
  const [activeTips, setActiveTips] = useState<Set<TipId>>(new Set());
  const lastShownAt = useRef<number>(0);

  /**
   * Returns true if the given tip can be shown given the current constraints:
   * - not already dismissed
   * - concurrent cap not reached
   * - throttle window has elapsed
   */
  const canShowTip = useCallback(
    (id: TipId): boolean => {
      if (readTipDismissed(id)) return false;
      if (activeTips.size >= MAX_CONCURRENT) return false;
      if (Date.now() - lastShownAt.current < THROTTLE_MS) return false;
      return true;
    },
    [activeTips],
  );

  /**
   * Shows a tip if canShowTip permits.
   * Updates lastShownAt timestamp and adds tip to activeTips.
   */
  const showTip = useCallback(
    (id: TipId): void => {
      if (!canShowTip(id)) return;
      lastShownAt.current = Date.now();
      setActiveTips((prev) => {
        const next = new Set(prev);
        next.add(id);
        return next;
      });
    },
    [canShowTip],
  );

  /**
   * Hides a tip without persisting dismiss state.
   * Used when the user navigates away or the triggering element unmounts.
   */
  const hideTip = useCallback((id: TipId): void => {
    setActiveTips((prev) => {
      const next = new Set(prev);
      next.delete(id);
      return next;
    });
  }, []);

  /**
   * Permanently dismisses a tip: persists to localStorage and hides it.
   * Subsequent canShowTip() calls for this id will always return false.
   */
  const onDismiss = useCallback(
    (id: TipId): void => {
      dismissTip(id);
      hideTip(id);
    },
    [hideTip],
  );

  return {
    canShowTip,
    showTip,
    hideTip,
    onDismiss,
    activeTips,
    isTipDismissed: readTipDismissed,
  };
}
