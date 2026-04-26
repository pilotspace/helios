/**
 * Pure onboarding utility functions.
 *
 * No side effects except markCelebrated() which writes to localStorage.
 * All functions are testable without mocking any module internals.
 *
 * Time rules per UI-SPEC Section J:
 *   05:00–11:59 → "Good morning"
 *   12:00–17:59 → "Good afternoon"
 *   18:00–04:59 → "Good evening"
 *
 * localStorage key: helios_first_artifact_celebrated
 * Value: "true" (string literal, strict equality check)
 */

const CELEBRATION_KEY = "helios_first_artifact_celebrated";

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
