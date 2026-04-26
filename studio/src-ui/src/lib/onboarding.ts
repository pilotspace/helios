/**
 * Pure onboarding utility functions.
 *
 * No side effects except markCelebrated(), dismissTip(), resetAllTips(),
 * and markFirstLaunchDismissed() which write to localStorage.
 * All functions are testable without mocking any module internals.
 *
 * Time rules per UI-SPEC Section J:
 *   05:00–11:59 → "Good morning"
 *   12:00–17:59 → "Good afternoon"
 *   18:00–04:59 → "Good evening"
 *
 * localStorage key: helios_first_artifact_celebrated
 * Value: "true" (string literal, strict equality check)
 *
 * Tip localStorage key pattern: helios_tooltip_dismissed_{tipId}
 * First launch key: helios_first_launch_dismissed
 */

const CELEBRATION_KEY = "helios_first_artifact_celebrated";

// ---------------------------------------------------------------------------
// Contextual tip state (localStorage-backed)
// ---------------------------------------------------------------------------

/** Prefix for all tip dismiss localStorage keys. */
const TIP_PREFIX = "helios_tooltip_dismissed_";

/**
 * The 5 contextual tip location IDs defined by the SESS-05 UI-SPEC.
 * These are const-asserted for use as a discriminated union (TipId).
 */
export const TIP_IDS = [
  "tip-slash-menu",
  "tip-at-mention",
  "tip-artifact-pane",
  "tip-memory-chip",
  "tip-byok-settings",
] as const;

/** A valid tip identifier. */
export type TipId = (typeof TIP_IDS)[number];

/**
 * Returns true if the given tip has been permanently dismissed by the user.
 *
 * Reads `helios_tooltip_dismissed_{id}` from localStorage.
 * Returns false on any read error (e.g. Safari private mode quota).
 */
export function isTipDismissed(id: TipId): boolean {
  try {
    return localStorage.getItem(`${TIP_PREFIX}${id}`) === "true";
  } catch {
    return false;
  }
}

/**
 * Marks a tip as permanently dismissed.
 *
 * Sets `helios_tooltip_dismissed_{id}=true` in localStorage.
 * Silently no-ops on write errors (storage quota, private mode).
 */
export function dismissTip(id: TipId): void {
  try {
    localStorage.setItem(`${TIP_PREFIX}${id}`, "true");
  } catch {
    // Storage unavailable — dismiss is best-effort
  }
}

/**
 * Resets all contextual tip dismiss state.
 *
 * Removes all `helios_tooltip_dismissed_*` keys from localStorage.
 * Called from Settings → General → "Reset onboarding tips" button.
 */
export function resetAllTips(): void {
  try {
    TIP_IDS.forEach((id) => localStorage.removeItem(`${TIP_PREFIX}${id}`));
  } catch {
    // Storage unavailable — reset is best-effort
  }
}

// ---------------------------------------------------------------------------
// First-launch screen state (localStorage-backed)
// ---------------------------------------------------------------------------

const FIRST_LAUNCH_KEY = "helios_first_launch_dismissed";

/**
 * Returns true if the first-launch screen has been permanently dismissed.
 *
 * Set on first provider added or when user clicks "Skip for now".
 */
export function isFirstLaunchDismissed(): boolean {
  try {
    return localStorage.getItem(FIRST_LAUNCH_KEY) === "true";
  } catch {
    return false;
  }
}

/**
 * Marks the first-launch screen as dismissed.
 *
 * Subsequent calls to isFirstLaunchDismissed() will return true.
 */
export function markFirstLaunchDismissed(): void {
  try {
    localStorage.setItem(FIRST_LAUNCH_KEY, "true");
  } catch {
    // Storage unavailable — dismiss is best-effort
  }
}

/**
 * Returns a time-appropriate greeting based on the given hour (0–23).
 *
 * @param hour - Current hour in 24h format (e.g. new Date().getHours())
 * @returns "Good morning" | "Good afternoon" | "Good evening"
 */
export function getGreeting(
  hour: number,
): "Good morning" | "Good afternoon" | "Good evening" {
  if (hour >= 5 && hour < 12) return "Good morning";
  if (hour >= 12 && hour < 18) return "Good afternoon";
  return "Good evening";
}

/**
 * Returns true if the first-artifact celebration has already been shown.
 *
 * Reads the `helios_first_artifact_celebrated` key from localStorage.
 * Returns false if the key is absent or has any value other than "true".
 */
export function hasBeenCelebrated(): boolean {
  return localStorage.getItem(CELEBRATION_KEY) === "true";
}

/**
 * Marks the first-artifact celebration as shown.
 *
 * Sets `helios_first_artifact_celebrated=true` in localStorage.
 * Subsequent calls to hasBeenCelebrated() will return true.
 */
export function markCelebrated(): void {
  localStorage.setItem(CELEBRATION_KEY, "true");
}
