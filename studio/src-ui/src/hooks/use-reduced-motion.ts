/**
 * useReducedMotion — React hook that returns true when the user has
 * requested reduced motion via the OS accessibility setting.
 *
 * Reads `(prefers-reduced-motion: reduce)` from the browser's matchMedia API.
 * Subscribes to runtime changes so the UI responds immediately when the user
 * toggles the OS setting without a page reload.
 *
 * Used by:
 *   - StateIndicator: skips spin animation on running state
 *   - SettingsPanel: disables slide-in animation in the content area
 *   - Any other component that uses CSS animations or transitions
 *
 * WCAG 2.1 Success Criterion 2.3.3 (Animation from Interactions, AAA):
 * This hook enables compliance with SC 2.3.3 and the AA precursor
 * "Pause, Stop, Hide" (SC 2.2.2) by giving components a reliable signal.
 *
 * @module
 */

import { useState, useEffect } from "react";

/** Media query for the OS reduced-motion preference. */
const QUERY = "(prefers-reduced-motion: reduce)";

/**
 * Returns `true` when the user has enabled the "Reduce Motion" OS setting.
 * Returns `false` if the setting is off or if `matchMedia` is unavailable
 * (e.g., in server-side rendering contexts).
 *
 * Subscribes to the `change` event so the value updates at runtime without
 * a page reload.
 *
 * @returns Boolean indicating whether reduced motion is currently preferred.
 */
export function useReducedMotion(): boolean {
  const [prefersReducedMotion, setPrefersReducedMotion] = useState<boolean>(
    () => {
      // Guard for environments where matchMedia is not available (SSR, Node.js)
      if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
        return false;
      }
      return window.matchMedia(QUERY).matches;
    },
  );

  useEffect(() => {
    if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
      return;
    }

    const mql = window.matchMedia(QUERY);

    function handleChange(event: { matches: boolean }) {
      setPrefersReducedMotion(event.matches);
    }

    mql.addEventListener("change", handleChange);

    // Sync once on mount in case state changed between the useState initializer
    // and the effect running (rare but possible in StrictMode double-invoke)
    setPrefersReducedMotion(mql.matches);

    return () => {
      mql.removeEventListener("change", handleChange);
    };
  }, []);

  return prefersReducedMotion;
}
